//! A gateway whose controller a program arms: without the program it leaves the bus.

use super::{
    MockFrame, Model, RATE_500K, capabilities, configure, loopback, state_after, tx_frame,
};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tests_common::{ARM_PLACES, Fate, TestDevice, TestProcessEventsAsync};
use tokio::time::sleep;
use wire_weaver::lifecycle::{Gate, Instant, Levels, Lifecycle, Step};
use wire_weaver::prelude::*;
use wire_weaver_client::{ClientConfig, Commander, Error, WwClient};
use ww_can_bus::ww_arming::End;
use ww_can_bus::{CanConfig, CanError, Capabilities, ErrorState, Mode, Status, TxFrame};
use ww_device::arming::Arms;
use ww_stream::sink::SinkCredit;
use ww_stream::tx::Counted;

const MS: Duration = Duration::from_millis(1);

/// The driver of the controller.
pub struct Controller {
    pub model: Arc<Mutex<Model>>,
}

impl Lifecycle for Controller {
    fn on_host_lost(&mut self, _now: Instant) -> Step {
        let mut model = self.model.lock().unwrap();
        model.config.mode = Mode::Off;
        model.status.state = state_after(Mode::Off);
        Step::Done
    }
}

/// The handlers of a gateway's server, with its `controller`, `can_rx_stream`, `can_tx_credit` and `stream_sessions`.
macro_rules! gateway_handlers {
    () => {
        fn can_lifecycle(&mut self) -> &mut impl Lifecycle {
            &mut self.controller
        }

        fn observe_state(&mut self) -> &mut api_impl::ObserveState {
            &mut self.observe
        }

        fn new_stream_session(&mut self) -> u32 {
            self.stream_sessions = self.stream_sessions.wrapping_add(1);
            self.stream_sessions
        }

        fn can_capabilities(
            &mut self,
            _cx: &mut Context<'_, impl EventOut>,
        ) -> RpcResult<Capabilities<'_>> {
            Ready(capabilities(false))
        }

        fn can_configure(
            &mut self,
            _cx: &mut Context<'_, impl EventOut>,
            config: CanConfig,
        ) -> RpcResult<Result<CanConfig, wire_weaver::Error<'_, CanError>>> {
            let configured = configure(&capabilities(false), &config);
            if let Ok(actual) = &configured {
                let mut model = self.controller.model.lock().unwrap();
                model.config = actual.clone();
                model.status.state = state_after(actual.mode);
            }
            Ready(configured)
        }

        fn can_config(&mut self, _cx: &mut Context<'_, impl EventOut>) -> RpcResult<CanConfig> {
            Ready(self.controller.model.lock().unwrap().config.clone())
        }

        fn get_can_status(
            &mut self,
            _cx: &mut Context<'_, impl EventOut>,
        ) -> GetResult<Status, CommonError<'_>> {
            Value(self.controller.model.lock().unwrap().status)
        }

        fn can_rx(&mut self, _cx: &mut Context<'_, impl EventOut>) -> RpcResult<()> {
            Ready(())
        }

        fn close_can_rx(&mut self, _cx: &mut Context<'_, impl EventOut>) {}

        fn stream_can_rx(&mut self) -> &mut Counted {
            &mut self.can_rx_stream
        }

        fn credit_can_tx(&mut self) -> &mut SinkCredit {
            &mut self.can_tx_credit
        }

        fn sideband_can_tx(
            &mut self,
            _cx: &mut Context<'_, impl EventOut>,
            _sideband: ww_client_server::StreamSideband,
        ) -> Option<ww_client_server::StreamSideband> {
            None
        }

        fn write_can_tx(&mut self, _cx: &mut Context<'_, impl EventOut>, value: TxFrame<'_>) {
            let frame = MockFrame {
                id: value.frame.id,
                kind: value.frame.kind,
                data: value.frame.data.as_slice().to_vec(),
            };
            self.controller.model.lock().unwrap().sent.push(frame);
            let len = self.can_tx_credit.last_item_len();
            self.can_tx_credit.free(len);
        }
    };
}

struct Server {
    arms: &'static Arms<ARM_PLACES>,
    controller: Controller,
    can_rx_stream: Counted,
    can_tx_credit: SinkCredit,
    stream_sessions: u32,
    observe: api_impl::ObserveState,
}

impl Server {
    fn lifecycle_gate(&self) -> &Gate {
        self.arms.gate()
    }

    gateway_handlers!();
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "the generated dispatch is async, and every handler here is not"
)]
mod api_impl {
    wire_weaver::ww_codegen!(
        io_can_api :: Gateway for super::Server,
        server = true, no_alloc = true, use_async = true,
        handler_model = "_=sync",
        method_model = "_=immediate",
        property_model = "_=get_set",
        omit = [
            "can.set_mode", "can.recover", "can.tx_abort", "can.tx_events", "can.bus_errors",
            "can.protocol_status", "can.bus_load", "can.detect_timing", "can.filters",
            "can.set_layout", "can.rx_buffers", "can.tx_buffers", "can.transceiver",
            "can.terminator", "can.test_pins", "can.arming.state"
        ],
    );
}

impl TestProcessEventsAsync for Server {
    type Medium = ();

    async fn process_request_from<'a>(
        &mut self,
        origin: &wire_weaver::CallContext,
        bytes: &[u8],
        scratch: &'a mut [u8],
        out: &mut impl EventOut,
        medium: (),
    ) -> Result<&'a [u8], ShrinkWrapError> {
        self.process_request_from(origin, bytes, scratch, out, medium)
            .await
    }

    fn arms(&self) -> Option<&'static Arms<ARM_PLACES>> {
        Some(self.arms)
    }

    fn levels(&mut self) -> Option<&mut dyn Levels> {
        Some(self)
    }
}

struct Client {
    cmd: Commander,
}

impl WwClient for Client {
    fn default_config() -> ClientConfig {
        ClientConfig::default()
    }

    fn try_from_cmd(cmd: Commander) -> Result<Self, Error> {
        Ok(Self { cmd })
    }
}

mod api_client {
    wire_weaver::ww_codegen!(
        io_can_api :: Gateway for super::Client,
        client = "std_client",
    );
}

/// The gateway on a bus, and its client. Call it on a `LocalSet`.
async fn start(path: &str) -> (TestDevice, Client, Arc<Mutex<Model>>) {
    let model = Arc::<Mutex<Model>>::default();
    let server = Server {
        arms: Box::leak(Box::new(Arms::new(&api_impl::ARMING))),
        controller: Controller {
            model: model.clone(),
        },
        can_rx_stream: Counted::new(),
        can_tx_credit: SinkCredit::new(super::TX_BUFFER),
        stream_sessions: 0,
        observe: api_impl::ObserveState::new(Default::default()),
    };
    let device = tests_common::start_device_async_udp(
        path,
        server,
        io_can_api::GATEWAY_FULL_GID,
        io_can_api::GATEWAY_WIRE_VERSION,
        tests_common::api!(api_impl),
        Box::new(|_| Fate::Deliver),
    );
    let config = |_| {
        ClientConfig::new()
            .in_process_path(device.path())
            .resolver(tests_common::resolver())
    };
    let client = Client::config(config).connect().await.expect("connect");
    let config = loopback(RATE_500K(), None);
    client.can().configure(config).call().await.unwrap();
    (device, client, model)
}

/// Runs a test on a `LocalSet`, where the device's task is.
pub fn local(test: impl Future<Output = ()> + 'static) -> Pin<Box<dyn Future<Output = ()>>> {
    Box::pin(async { tokio::task::LocalSet::new().run_until(test).await })
}

fn mode(model: &Mutex<Model>) -> Mode {
    model.lock().unwrap().config.mode
}

#[tokio::test(start_paused = true)]
async fn a_gateway_leaves_the_bus_without_its_program() {
    local(async {
        let (_device, client, model) = start("io_can/gateway_lost").await;
        let armed = client.can().arm("gateway").send().await.unwrap();
        let mut tx = client.can().tx().await.unwrap();
        let frame = MockFrame::std(0x42, &[1]);
        tx.send_owned(tx_frame(&frame, None)).await.unwrap();
        tx.flush().await.unwrap();
        // signs of life keep it on the bus for longer than the time in force
        for _ in 0..10 {
            sleep(100 * MS).await;
            armed.alive().await.unwrap();
        }
        assert_eq!(model.lock().unwrap().sent, std::slice::from_ref(&frame));
        assert_eq!(mode(&model), Mode::InternalLoopback);

        sleep(700 * MS).await;
        assert_eq!(mode(&model), Mode::Off);
        let lost = armed.alive().await.unwrap_err();
        assert!(matches!(lost, Error::ArmingLost(_)), "{lost:?}");
        // the sink ended with the arming: a frame that is sent on it goes nowhere
        drop(tx.send_owned(tx_frame(&frame, None)).await);
        sleep(100 * MS).await;
        assert_eq!(model.lock().unwrap().sent.len(), 1);

        // it doesn't come back by itself, a program configures it again
        drop(armed);
        let status = client.can().read_status().read().await.unwrap();
        assert_eq!(status.state, ErrorState::Stopped);
        let armed = client.can().arm("gateway").send().await.unwrap();
        let config = loopback(RATE_500K(), None);
        client.can().configure(config).call().await.unwrap();
        assert_eq!(mode(&model), Mode::InternalLoopback);
        armed.disarm(End::Closed).send().await.unwrap();
    })
    .await;
}

/// The library pings, and the handle's end tells the device that the program is gone.
#[tokio::test(start_paused = true)]
async fn a_gateway_leaves_the_bus_when_its_program_drops_the_handle() {
    local(async {
        let (_device, client, model) = start("io_can/gateway_dropped").await;
        let armed = client.can().arm("gateway").auto_ping().send().await;
        let armed = armed.unwrap();
        let mut tx = client.can().tx().await.unwrap();
        let frame = MockFrame::std(0x42, &[1]);
        tx.send_owned(tx_frame(&frame, None)).await.unwrap();
        tx.flush().await.unwrap();
        // longer than the time in force
        sleep(1000 * MS).await;
        assert_eq!(model.lock().unwrap().sent, [frame]);
        assert_eq!(mode(&model), Mode::InternalLoopback);

        drop(armed);
        sleep(100 * MS).await;
        assert_eq!(mode(&model), Mode::Off, "long before the time is over");
    })
    .await;
}

/// The hold is optional: a bench tool sends without arming anything.
#[tokio::test(start_paused = true)]
async fn a_gateway_works_for_a_program_that_arms_nothing() {
    local(async {
        let (_device, client, model) = start("io_can/gateway_plain").await;
        let mut tx = client.can().tx().await.unwrap();
        let frame = MockFrame::std(0x42, &[1]);
        tx.send_owned(tx_frame(&frame, None)).await.unwrap();
        tx.flush().await.unwrap();
        sleep(3000 * MS).await;
        assert_eq!(model.lock().unwrap().sent, [frame]);
        assert_eq!(mode(&model), Mode::InternalLoopback);
    })
    .await;
}
