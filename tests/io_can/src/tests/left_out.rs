//! The gateway of [`arming`](super::arming) on a device that leaves `Can::arming` out, though its API declares a hold
//! time: nobody arms it, and it works for every program.

use super::arming::{Controller, local};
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
use ww_stream::sink::SinkCredit;
use ww_stream::tx::Counted;

const MS: Duration = Duration::from_millis(1);

struct Server {
    gate: Gate,
    controller: Controller,
    can_rx_stream: Counted,
    can_tx_credit: SinkCredit,
    stream_sessions: u32,
    observe: api_impl::ObserveState,
}

impl Server {
    fn lifecycle_gate(&self) -> &Gate {
        &self.gate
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
        gate: Gate::new(),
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

#[tokio::test(start_paused = true)]
async fn a_gateway_without_the_trait_refuses_to_be_armed() {
    local(async {
        let (_device, client, model) = start("io_can/left_out").await;
        let armed = client.can().arm("gateway").send().await;
        let error = armed.map(drop).expect_err("no arming here");
        assert!(
            matches!(&error, Error::RemoteError(error) if matches!(error.kind, ErrorKindOwned::Unimplemented)),
            "{error:?}"
        );

        // the refusal took nothing: a program sends as before, also past the hold time
        let mut tx = client.can().tx().await.unwrap();
        let frame = MockFrame::std(0x42, &[1]);
        tx.send_owned(tx_frame(&frame, None)).await.unwrap();
        tx.flush().await.unwrap();
        sleep(1000 * MS).await;
        assert_eq!(model.lock().unwrap().sent, [frame]);
        assert_eq!(model.lock().unwrap().config.mode, Mode::InternalLoopback);
    })
    .await;
}
