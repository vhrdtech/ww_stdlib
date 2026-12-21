//! A device mounting `ww_gpio::Bank` with a detail type of its own (API-80, see `docs/ww_error.md`): the trait is
//! the standard one, and the device answers a pin claim (`set_mode`) with `InUse { by: Detail::Typed(..) }` or
//! `Refused { reason: Detail::Typed(..) }`. The client decodes the detail as `PinDetail` and prints its doc line.

/// The server: pins 0 and 1 belong to the LEDs, pin 2 to the console, pin 3 is a supply enable that may not be
/// driven; the other pins take any mode.
pub mod server {
    use gpio_detail_api::PinDetail;
    use tests_common::TestProcessEvents;
    use wire_weaver::prelude::*;
    use ww_gpio::{
        BankCapabilities, BankConfig, GpioError, IoLevel, IoPinEnabledEvents, Level, Mode,
        PinCapabilities, Pull, Speed,
    };
    use ww_stream::tx::Counted;

    type PinError<'i> = wire_weaver::Error<'i, GpioError, PinDetail>;
    type Chain2 = [ww_client_server::ResourceIndex; 2];

    pub struct Server {
        modes: [Mode; 6],
        event: Counted,
        sessions: u32,
    }

    impl Default for Server {
        fn default() -> Self {
            Self {
                modes: [Mode::Input; 6],
                event: Counted::default(),
                sessions: 0,
            }
        }
    }

    #[expect(
        clippy::unused_self,
        reason = "the generated dispatch calls every handler as a method"
    )]
    impl Server {
        // --8<-- [start:claim]
        /// The device's pin claim rule: who holds a pin, or why it is not for the host to drive.
        fn claim(pin: usize) -> Result<(), CommonError<'static, PinDetail>> {
            match pin {
                0 | 1 => Err(CommonError::InUse {
                    by: Detail::Typed(PinDetail::Leds),
                }),
                2 => Err(CommonError::InUse {
                    by: Detail::Typed(PinDetail::Console),
                }),
                3 => Err(CommonError::Refused {
                    reason: Detail::Typed(PinDetail::SupplyEnable),
                }),
                _ => Ok(()),
            }
        }
        // --8<-- [end:claim]

        fn pin(chain: Chain2) -> usize {
            chain[1].get().0 as usize
        }

        fn bank_capabilities(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: [ww_client_server::ResourceIndex; 1],
        ) -> RpcResult<BankCapabilities<'_>> {
            Ready(BankCapabilities {
                io_levels: MaxLen::new(RefVec::Slice {
                    slice: &const { [IoLevel::new(3300)] },
                })
                .unwrap(),
                io_level_min: None,
                io_level_max: None,
                push_pull: true,
                open_drain: false,
                input: true,
                individually_configurable_pins: true,
                custom_mode: Default::default(),
                custom_pull: Default::default(),
                custom_speed: Default::default(),
            })
        }

        fn bank_configure(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: [ww_client_server::ResourceIndex; 1],
            _config: BankConfig,
        ) -> RpcResult<Result<BankConfig, PinError<'_>>> {
            Ready(Ok(BankConfig {
                io_level: Some(IoLevel::new(3300)),
            }))
        }

        fn bank_name(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: [ww_client_server::ResourceIndex; 1],
        ) -> RpcResult<&'_ str> {
            Ready("PA")
        }

        fn new_stream_session(&mut self) -> u32 {
            self.sessions = self.sessions.wrapping_add(1);
            self.sessions
        }

        fn valid_indices_root_bank(&mut self) -> ValidIndices<'_> {
            ValidIndices::range_u32(0..1)
        }

        fn valid_indices_root_bank_pin(
            &mut self,
            _index_chain: [ww_client_server::ResourceIndex; 1],
        ) -> ValidIndices<'_> {
            ValidIndices::range_u32(0..6)
        }

        fn bank_pin_set_output_level(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: Chain2,
            _level: Level,
        ) -> RpcResult<()> {
            Ready(())
        }

        fn bank_pin_toggle(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: Chain2,
        ) -> RpcResult<()> {
            Ready(())
        }

        fn bank_pin_output_level(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: Chain2,
        ) -> RpcResult<Level> {
            Ready(Level::Low)
        }

        fn bank_pin_input_level(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: Chain2,
        ) -> RpcResult<Level> {
            Ready(Level::Low)
        }

        fn bank_pin_event(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: Chain2,
            _enabled: IoPinEnabledEvents<'_>,
        ) -> RpcResult<Result<(), PinError<'_>>> {
            Ready(Err(CommonError::Unsupported.into()))
        }

        fn close_bank_pin_event(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: Chain2,
        ) {
        }

        fn stream_bank_pin_event(&mut self, _index_chain: Chain2) -> &mut Counted {
            &mut self.event
        }

        fn bank_pin_set_mode(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            index_chain: Chain2,
            mode: Mode,
            _initial: Option<Level>,
        ) -> RpcResult<Result<(), PinError<'_>>> {
            let pin = Self::pin(index_chain);
            if let Err(e) = Self::claim(pin) {
                return Ready(Err(e.into()));
            }
            self.modes[pin] = mode;
            Ready(Ok(()))
        }

        fn bank_pin_mode(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            index_chain: Chain2,
        ) -> RpcResult<Mode> {
            Ready(self.modes[Self::pin(index_chain)])
        }

        fn set_bank_pin_pull(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: Chain2,
            _value: Pull,
        ) -> SetResult<PinError<'_>> {
            Set
        }

        fn get_bank_pin_pull(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: Chain2,
        ) -> GetResult<Pull, PinError<'_>> {
            Value(Pull::None)
        }

        fn set_bank_pin_speed(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: Chain2,
            _value: Speed,
        ) -> SetResult<PinError<'_>> {
            Set
        }

        fn get_bank_pin_speed(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: Chain2,
        ) -> GetResult<Speed, PinError<'_>> {
            Value(Speed::Medium)
        }

        fn bank_pin_capabilities(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: Chain2,
        ) -> RpcResult<PinCapabilities<'_>> {
            Ready(PinCapabilities {
                modes: MaxLen::new_unchecked(RefVec::Slice {
                    slice: &[Mode::PushPullOutput, Mode::Input],
                }),
                pulls: MaxLen::new_unchecked(RefVec::Slice {
                    slice: &[Pull::None],
                }),
                speeds: MaxLen::new_unchecked(RefVec::Slice {
                    slice: &[Speed::Medium],
                }),
                events: false,
                name: MaxLen::new_unchecked("pin"),
            })
        }
    }

    pub mod api_impl {
        wire_weaver::ww_codegen!(
            gpio_detail_api :: GpioDetailTest for super::Server,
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

    /// The server on `path` through the real host event loop (`tests_common::start_device`).
    pub fn start(path: &str) -> tests_common::TestDevice {
        tests_common::start_device(
            path,
            Server::default(),
            gpio_detail_api::GPIO_DETAIL_TEST_FULL_GID,
            gpio_detail_api::GPIO_DETAIL_TEST_WIRE_VERSION,
            tests_common::api!(api_impl),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::server::start;
    use gpio_detail_api::PinDetail;
    use wire_weaver::prelude::*;
    use wire_weaver_client::{CallError, ClientConfig, Commander, WwClient};
    use ww_gpio::{GpioError, Mode};

    pub struct Client {
        cmd: Commander,
    }

    impl WwClient for Client {
        fn default_config() -> ClientConfig {
            ClientConfig::default()
        }

        fn try_from_cmd(cmd: Commander) -> Result<Self, wire_weaver_client::Error> {
            Ok(Self { cmd })
        }
    }

    mod api_client {
        wire_weaver::ww_codegen!(
            gpio_detail_api :: GpioDetailTest for super::Client,
            client = "std_client",
        );
    }

    async fn connect(path: &str) -> (tests_common::TestDevice, Client) {
        let device = start(path);
        let client = Client::config(|c| {
            c.in_process_path(device.path())
                .resolver(tests_common::resolver())
        })
        .connect()
        .await
        .expect("connect");
        (device, client)
    }

    /// The error of a refused `set_mode` of `pin`.
    async fn refused(client: &Client, pin: u32) -> CallError<GpioError> {
        client
            .bank(0)
            .pin(pin)
            .set_mode(Mode::PushPullOutput, None)
            .call()
            .await
            .unwrap_err()
    }

    // --8<-- [start:client]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_pin_claim_is_refused_with_a_typed_holder() {
        let (_device, client) = connect("gpio_detail/holder").await;

        let e = refused(&client, 0).await;
        let CallError::Common(reply) = &e else {
            panic!("expected CallError::Common, got {e:?}");
        };
        assert_eq!(
            reply.typed::<PinDetail>().unwrap(),
            CommonErrorOwned::InUse {
                by: DetailOwned::Typed(PinDetail::Leds)
            }
        );
        assert_eq!(e.to_string(), "In use by the LEDs");

        let e = refused(&client, 2).await;
        assert_eq!(e.to_string(), "In use by the console UART");
    }
    // --8<-- [end:client]

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_pin_claim_is_refused_with_a_typed_rule() {
        let (_device, client) = connect("gpio_detail/rule").await;
        let e = refused(&client, 3).await;
        let CallError::Common(reply) = &e else {
            panic!("expected CallError::Common, got {e:?}");
        };
        assert_eq!(
            reply.typed::<PinDetail>().unwrap(),
            CommonErrorOwned::Refused {
                reason: DetailOwned::Typed(PinDetail::SupplyEnable)
            }
        );
        assert_eq!(
            e.to_string(),
            "Refused: a safety rule: the pin is a supply enable"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_free_pin_takes_the_mode() {
        let (_device, client) = connect("gpio_detail/free").await;
        client
            .bank(0)
            .pin(5)
            .set_mode(Mode::PushPullOutput, None)
            .call()
            .await
            .unwrap();
        assert_eq!(
            client.bank(0).pin(5).mode().call().await.unwrap(),
            Mode::PushPullOutput
        );
    }
}
