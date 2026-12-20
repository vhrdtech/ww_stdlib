//! `ww_logic_analyzer` end to end: a mock analyzer on `ww_device::Server` through `tests_common::start_device`,
//! the generated client through the real host event loop. The mock samples a made-up signal on 8 pins, so every
//! capture has known contents.

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use tests_common::TestDevice;
    use wire_weaver::prelude::*;
    use ww_logic_analyzer::*;
    use ww_si::ww_numeric::NumericValue;
    use ww_si::{Bytes, Prefix};

    /// Samples of memory: the most a capture holds.
    const MEMORY_SAMPLES: u32 = 4096;

    /// The signal on the pins of the mock, at absolute sample `k`: pin 0 is a clock with a period of 8 samples, pin 1
    /// goes high at sample 20 and stays, pin 2 is high for 10 samples out of 20.
    fn pins(k: u32) -> u8 {
        let clock = (k / 4) % 2;
        let data = u32::from(k >= 20);
        let busy = u32::from((k / 10) % 2 == 1);
        (clock | data << 1 | busy << 2) as u8
    }

    mod sync_server {
        use super::*;
        use tests_common::TestProcessEvents;

        const CHANNELS: usize = 3;

        pub struct Server {
            pub channels: [ChannelInfo<'static>; CHANNELS],
            pub rates: [RateLimit; 1],
            /// The pins of the capture, in the order of its configuration: bit `i` of a sample is pin `pins[i]`.
            pub pins: Vec<u8>,
            pub samples: Vec<u8>,
            pub edges: Vec<Index<Sample, u32>>,
            pub status: CaptureStatus,
            pub last: Option<CaptureActual>,
        }

        #[expect(
            clippy::unused_self,
            reason = "the generated dispatch calls every handler as a method"
        )]
        #[expect(
            clippy::needless_pass_by_value,
            reason = "the generated dispatch hands every argument over by value"
        )]
        impl Server {
            pub fn new() -> Self {
                let channel = |name: &'static str, pin: u8| ChannelInfo {
                    name: MaxLen::new_unchecked(name),
                    gpio_pin: Some(Index::new(pin)),
                    threshold: None,
                };
                Self {
                    channels: [channel("CLK", 0), channel("DATA", 1), channel("BUSY", 2)],
                    rates: [RateLimit {
                        channels: Count::new(CHANNELS as u8),
                        max_rate: Hertz::from_parts(Prefix::Mega, NumericValue::U32(10)),
                    }],
                    pins: Vec::new(),
                    samples: Vec::new(),
                    edges: Vec::new(),
                    status: CaptureStatus::Idle,
                    last: None,
                }
            }

            /// The first sample at or after `from` where `pin` meets `when`, found in the made-up signal.
            fn find(pin: u8, when: Condition, from: u32) -> Option<u32> {
                let level = |k: u32| pins(k) >> pin & 1 == 1;
                (from.max(1)..from + 1000).find(|&k| match when {
                    Condition::Low => !level(k),
                    Condition::High => level(k),
                    Condition::Rising => level(k) && !level(k - 1),
                    Condition::Falling => !level(k) && level(k - 1),
                    Condition::AnyEdge => level(k) != level(k - 1),
                    Condition::Unknown(_) => false,
                })
            }

            fn la_capabilities(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
            ) -> RpcResult<LaCapabilities<'_>> {
                Ready(LaCapabilities {
                    channels: MaxLen::new_unchecked(RefVec::Slice {
                        slice: &self.channels,
                    }),
                    rates: MaxLen::new_unchecked(RefVec::Slice { slice: &self.rates }),
                    memory: Bytes::new(MEMORY_SAMPLES),
                    storage: Encoding::Raw,
                    raw: true,
                    transitions: true,
                    trigger: TriggerCapabilities {
                        max_stages: Count::new(1),
                        max_conditions: Count::new(1),
                        edges: true,
                        uart_byte: false,
                        i2c_address: false,
                        spi_first_byte: false,
                        external: false,
                        trigger_out: false,
                    },
                })
            }

            // --8<-- [start:capture]
            fn la_capture(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
                config: CaptureConfig<'_>,
            ) -> RpcResult<Result<CaptureActual, wire_weaver::Error<'_, LaError>>> {
                let mut pins = Vec::new();
                for channel in config.channels.iter() {
                    let channel = channel.expect("a channel index").get();
                    if usize::from(channel) >= CHANNELS {
                        return Ready(Err(LaError::NoSuchChannel.into()));
                    }
                    pins.push(channel);
                }
                let (samples, pre) = (config.samples.get(), config.pre_trigger.get());
                if samples == 0 || samples > MEMORY_SAMPLES || pre > samples {
                    return Ready(Err(CommonError::InvalidArgument {
                        arg: Index::new(0),
                        reason: Detail::text("depth out of range"),
                    }
                    .into()));
                }
                // where the capture starts in the signal, and the sample that triggered it
                let (start, trigger_at) = match &config.trigger {
                    Trigger::Now => (0, None),
                    Trigger::Stages(stages) => {
                        let Some(Ok(TriggerStage::Pattern(conditions))) = stages.iter().next()
                        else {
                            return Ready(Err(CommonError::Unsupported.into()));
                        };
                        let Some(Ok(condition)) = conditions.iter().next() else {
                            return Ready(Err(CommonError::Unsupported.into()));
                        };
                        let Some(&pin) = pins.get(usize::from(condition.channel.get())) else {
                            return Ready(Err(LaError::NoSuchChannel.into()));
                        };
                        let Some(k) = Self::find(pin, condition.when, pre) else {
                            return Ready(Err(CommonError::Unsupported.into()));
                        };
                        (k - pre, Some(Index::new(pre)))
                    }
                    _ => return Ready(Err(CommonError::Unsupported.into())),
                };
                self.samples = (start..start + samples)
                    .map(|k| {
                        pins.iter()
                            .enumerate()
                            .map(|(i, &pin)| (super::pins(k) >> pin & 1) << i)
                            .sum()
                    })
                    .collect();
                self.pins = pins;
                let actual = CaptureActual {
                    rate: config.rate,
                    samples: config.samples,
                    layout: RawLayout {
                        width: Fixed::new(8),
                    },
                };
                self.last = Some(actual);
                self.status = CaptureStatus::Done {
                    t_first: Second::from_parts(Prefix::Micro, NumericValue::U32(1_000)),
                    trigger_at,
                    samples: config.samples,
                };
                Ready(Ok(actual))
            }
            // --8<-- [end:capture]

            fn la_rearm(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
            ) -> RpcResult<Result<CaptureActual, wire_weaver::Error<'_, LaError>>> {
                Ready(Err(CommonError::WrongState {
                    reason: Detail::text("nothing was configured"),
                }
                .into()))
            }

            fn la_status(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
            ) -> RpcResult<CaptureStatus> {
                Ready(self.status)
            }

            // --8<-- [start:read_raw]
            fn la_read_raw(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
                range: SampleRange,
            ) -> RpcResult<Result<RawChunk<'_>, wire_weaver::Error<'_, LaError>>> {
                if !matches!(self.status, CaptureStatus::Done { .. }) {
                    return Ready(Err(CommonError::WrongState {
                        reason: Detail::text("no finished capture"),
                    }
                    .into()));
                }
                let first = range.first.get() as usize;
                if first >= self.samples.len() {
                    return Ready(Err(CommonError::InvalidArgument {
                        arg: Index::new(0),
                        reason: Detail::text("outside the capture"),
                    }
                    .into()));
                }
                // one byte per sample, and a reply holds at most MAX_READ_LEN bytes
                let end = (first + range.count.get() as usize)
                    .min(self.samples.len())
                    .min(first + MAX_READ_LEN.get() as usize);
                Ready(Ok(RawChunk {
                    first: range.first,
                    samples: Count::new((end - first) as u32),
                    data: MaxLen::new_unchecked(RefVec::Slice {
                        slice: &self.samples[first..end],
                    }),
                }))
            }
            // --8<-- [end:read_raw]

            // --8<-- [start:read_transitions]
            fn la_read_transitions(
                &mut self,
                _cx: &mut Context<'_, impl BlockingEventOut>,
                channel: Index<Channel, u8>,
                from: Index<Sample, u32>,
            ) -> RpcResult<Result<TransitionsChunk<'_>, wire_weaver::Error<'_, LaError>>>
            {
                if !matches!(self.status, CaptureStatus::Done { .. }) {
                    return Ready(Err(CommonError::WrongState {
                        reason: Detail::text("no finished capture"),
                    }
                    .into()));
                }
                let bit = channel.get();
                if usize::from(bit) >= self.pins.len() {
                    return Ready(Err(LaError::NoSuchChannel.into()));
                }
                let from = from.get() as usize;
                if from >= self.samples.len() {
                    return Ready(Err(CommonError::InvalidArgument {
                        arg: Index::new(1),
                        reason: Detail::text("outside the capture"),
                    }
                    .into()));
                }
                let level = |k: usize| self.samples[k] >> bit & 1;
                self.edges.clear();
                let mut scanned_to = self.samples.len();
                for k in from + 1..self.samples.len() {
                    if level(k) != level(k - 1) {
                        if self.edges.len() == MAX_EDGES {
                            scanned_to = k;
                            break;
                        }
                        self.edges.push(Index::new(k as u32));
                    }
                }
                Ready(Ok(TransitionsChunk {
                    channel,
                    level: if level(from) == 1 {
                        Level::High
                    } else {
                        Level::Low
                    },
                    from: Index::new(from as u32),
                    scanned_to: Index::new(scanned_to as u32),
                    edges: Series::new(&self.edges),
                }))
            }
            // --8<-- [end:read_transitions]

            fn la_abort(&mut self, _cx: &mut Context<'_, impl BlockingEventOut>) -> RpcResult<()> {
                self.status = CaptureStatus::Idle;
                self.samples.clear();
                Ready(())
            }
        }

        pub mod api_impl {
            wire_weaver::ww_codegen!(
                logic_analyzer_api :: LogicAnalyzerTest for super::Server,
                server = true, no_alloc = true, use_async = false,
                method_model = "_=immediate",
                property_model = "_=get_set",
            );
        }

        impl TestProcessEvents for Server {
            type Medium = ();

            fn process_request_from<'a>(
                &mut self,
                origin: &wire_weaver::CallContext,
                bytes: &[u8],
                scratch: &'a mut [u8],
                out: &mut impl BlockingEventOut,
                medium: (),
            ) -> Result<&'a [u8], ShrinkWrapError> {
                self.process_request_from(origin, bytes, scratch, out, medium)
            }
        }
    }

    mod std_client {
        use wire_weaver_client::{ClientConfig, Commander, WwClient};

        pub struct StdClient {
            pub cmd: Commander,
        }

        impl WwClient for StdClient {
            fn default_config() -> ClientConfig {
                ClientConfig::default()
            }

            fn try_from_cmd(cmd: Commander) -> Result<Self, wire_weaver_client::Error> {
                Ok(Self { cmd })
            }
        }

        mod api_client {
            wire_weaver::ww_codegen!(
                logic_analyzer_api :: LogicAnalyzerTest for super::StdClient,
                client = "std_client",
            );
        }
    }

    use std_client::StdClient;

    fn start(path: &str) -> TestDevice {
        tracing_subscriber::fmt::try_init().ok();
        tests_common::start_device(
            path,
            sync_server::Server::new(),
            logic_analyzer_api::LOGIC_ANALYZER_TEST_FULL_GID,
            logic_analyzer_api::LOGIC_ANALYZER_TEST_WIRE_VERSION,
            tests_common::api!(sync_server::api_impl),
        )
    }

    async fn connect(device: &TestDevice) -> StdClient {
        StdClient::config(|c| {
            c.in_process_path(device.path())
                .resolver(tests_common::resolver())
        })
        .connect()
        .await
        .expect("connect")
    }

    fn khz(n: u32) -> Hertz {
        Hertz::from_parts(Prefix::Kilo, NumericValue::U32(n))
    }

    /// A capture of the three channels, `samples` long, started by `trigger`.
    fn config(samples: u32, pre: u32, trigger: TriggerOwned) -> CaptureConfigOwned {
        CaptureConfigOwned {
            channels: MaxLen::new_unchecked([0, 1, 2].map(Index::new).to_vec()),
            rate: khz(100),
            samples: Count::new(samples),
            pre_trigger: Count::new(pre),
            trigger,
            threshold: None,
            trigger_out: false,
        }
    }

    // --8<-- [start:capture_now]
    /// Takes a capture at once and reads back all of its samples.
    async fn capture_now(client: &StdClient) -> Vec<u8> {
        let actual = client
            .la()
            .capture(config(64, 0, TriggerOwned::Now))
            .call()
            .await
            .expect("capture");
        assert_eq!(actual.samples.get(), 64);
        let status = client.la().status().call().await.expect("status");
        assert!(matches!(
            status,
            CaptureStatus::Done {
                trigger_at: None,
                ..
            }
        ));
        let chunk = client
            .la()
            .read_raw(SampleRange {
                first: Index::new(0),
                count: Count::new(64),
            })
            .call()
            .await
            .expect("read_raw");
        chunk.data.iter().copied().collect()
    }
    // --8<-- [end:capture_now]

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn capabilities_list_channels_and_triggers() {
        let device = start("logic_analyzer/capabilities");
        let client = connect(&device).await;
        let caps = client.la().capabilities().call().await.expect("caps");
        let names: Vec<_> = caps.channels.iter().map(|c| c.name.to_string()).collect();
        assert_eq!(names, ["CLK", "DATA", "BUSY"]);
        assert!(caps.raw && caps.transitions);
        assert_eq!(caps.trigger.max_stages.get(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_immediate_capture_reads_back_the_signal() {
        let device = start("logic_analyzer/now");
        let client = connect(&device).await;
        let samples = capture_now(&client).await;
        assert_eq!(samples.len(), 64);
        for (k, word) in samples.iter().enumerate() {
            assert_eq!(*word, pins(k as u32), "sample {k}");
        }
    }

    // --8<-- [start:trigger]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_pattern_trigger_keeps_the_samples_before_it() {
        let device = start("logic_analyzer/trigger");
        let client = connect(&device).await;
        // channel 1, DATA, rises at sample 20 of the signal; keep 8 samples before it
        let rising_data =
            TriggerOwned::Stages(MaxLen::new_unchecked(vec![TriggerStageOwned::Pattern(
                MaxLen::new_unchecked(vec![ChannelCondition {
                    channel: Index::new(1),
                    when: Condition::Rising,
                }]),
            )]));
        client
            .la()
            .capture(config(32, 8, rising_data))
            .call()
            .await
            .expect("capture");
        let CaptureStatus::Done {
            trigger_at,
            samples,
            ..
        } = client.la().status().call().await.expect("status")
        else {
            panic!("a capture of known contents is done at once");
        };
        assert_eq!(trigger_at.map(|t| t.get()), Some(8));
        assert_eq!(samples.get(), 32);
    }
    // --8<-- [end:trigger]

    // --8<-- [start:errors]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn mistakes_are_refused_with_their_error() {
        let device = start("logic_analyzer/errors");
        let client = connect(&device).await;
        // reading before any capture
        let early = client
            .la()
            .read_raw(SampleRange {
                first: Index::new(0),
                count: Count::new(8),
            })
            .call()
            .await;
        assert!(matches!(
            early.unwrap_err().common(),
            Some(CommonErrorOwned::WrongState { .. })
        ));
        // a channel the device does not have
        let mut wrong = config(16, 0, TriggerOwned::Now);
        wrong.channels = MaxLen::new_unchecked(vec![Index::new(7)]);
        let result = client.la().capture(wrong).call().await;
        assert_eq!(result.unwrap_err().device(), Some(&LaError::NoSuchChannel));
    }
    // --8<-- [end:errors]

    /// The waveform of a capture, one row per channel: `#` for high and `_` for low.
    fn waveform(names: &[&str], samples: &[u8]) -> String {
        let mut text = String::new();
        for (bit, name) in names.iter().enumerate() {
            let row: String = samples
                .iter()
                .map(|word| if word >> bit & 1 == 1 { '#' } else { '_' })
                .collect();
            writeln!(text, "{name:<5}{row}").unwrap();
        }
        text
    }

    /// What the book shows: a capture drawn as a waveform, and the edges that the device finds on one channel.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn book_output_capture() {
        let device = start("logic_analyzer/book");
        let client = connect(&device).await;
        let samples = capture_now(&client).await;
        let mut text = String::from("capture of 64 samples at 100 kHz\n");
        text += &waveform(&["CLK", "DATA", "BUSY"], &samples);
        // --8<-- [start:edges]
        let clock = client
            .la()
            .read_transitions(Index::new(0), Index::new(0))
            .call()
            .await
            .expect("read_transitions");
        // --8<-- [end:edges]
        let edges: Vec<u32> = clock.edges.iter().map(|e| e.get()).collect();
        writeln!(
            text,
            "\nCLK starts {:?}, toggles at samples {edges:?}, scanned to {}",
            clock.level,
            clock.scanned_to.get()
        )
        .unwrap();
        book_outputs::check("logic_analyzer/capture.txt", &text);
    }
}
