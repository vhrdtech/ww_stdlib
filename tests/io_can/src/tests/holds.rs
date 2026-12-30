//! The gateway of [`arming`](super::arming) on a device that takes holds: its table is `Holds`, and it leaves
//! `Can::arming` out.

use super::arming::Controller;
use super::{
    MockFrame, Model, RATE_500K, capabilities, configure, loopback, state_after, tx_frame,
};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tests_common::{Fate, TestDevice, TestProcessEventsAsync};
use tokio::time::sleep;
use wire_weaver::lifecycle::{Gate, Levels, Lifecycle};
use wire_weaver::prelude::*;
use wire_weaver_client::{ClientConfig, Commander, Error, WwClient};
use ww_can_bus::{CanConfig, CanError, Capabilities, Mode, Status, TxFrame};
use ww_client_server::ErrorKindOwned;
use ww_device::lifecycle::{HoldTable, Holds};
use ww_stream::sink::SinkCredit;
use ww_stream::tx::Counted;

const MS: Duration = Duration::from_millis(1);

struct Server {
    holds: &'static Holds<{ api_impl::PLACES }>,
    controller: Controller,
    can_rx_stream: Counted,
    can_tx_credit: SinkCredit,
    stream_sessions: u32,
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
    fn lifecycle_gate(&self) -> &Gate {
        self.holds.gate()
    }

    gateway_handlers!();
}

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
            "can.terminator", "can.test_pins", "can.arming"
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

    fn holds(&self) -> Option<&'static dyn HoldTable> {
        Some(self.holds)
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
        holds: Box::leak(Box::new(Holds::new())),
        controller: Controller {
            model: model.clone(),
        },
        can_rx_stream: Counted::new(),
        can_tx_credit: SinkCredit::new(super::TX_BUFFER),
        stream_sessions: 0,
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

#[tokio::test(start_paused = true)]
async fn a_held_gateway_leaves_the_bus_without_its_program() {
    let test = async {
        let (_device, client, model) = start("io_can/held_lost").await;
        // nobody can arm it: the device takes holds
        let armed = client.can().arm("gateway").send().await;
        let error = armed.err().expect("no arming here");
        assert!(
            matches!(&error, Error::RemoteError(error) if matches!(error.kind, ErrorKindOwned::Unimplemented)),
            "{error:?}"
        );

        let hold = client.can().hold("gateway").auto_feed().take().await;
        let hold = hold.unwrap();
        let mut tx = client.can().tx().await.unwrap();
        let frame = MockFrame::std(0x42, &[1]);
        tx.send_owned(tx_frame(&frame, None)).await.unwrap();
        tx.flush().await.unwrap();
        // longer than the hold time
        sleep(1000 * MS).await;
        assert_eq!(model.lock().unwrap().sent, [frame]);
        let mode = || model.lock().unwrap().config.mode;
        assert_eq!(mode(), Mode::InternalLoopback);

        drop(hold);
        sleep(700 * MS).await;
        assert_eq!(mode(), Mode::Off);
    };
    tokio::task::LocalSet::new().run_until(test).await;
}
