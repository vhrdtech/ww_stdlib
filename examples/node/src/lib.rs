//! Client of the sensor node example device ([`node_api`]), and the device simulated on a PC.
//!
//! [Node] is the host side: the generated calls `device().firmware().read_FIRMWARE()`, `measure()` and the rest.
//! [simulated] runs the device itself, `node_device`, over WebSocket: from a TCP listener in the `node_sim`
//! example, or in process for tests.
//!
//! ```text
//! terminal 1: cargo run -p node --example node_sim
//! terminal 2: cargo run -p node --example node_about
//! ```

use std::future::Future;

use futures_util::Stream;
use futures_util::io::{AsyncRead, AsyncWrite};
use node_device::Node as Device;
pub use wire_weaver_client::ClientConfig;
use wire_weaver_client::in_process::TokioClock;
use wire_weaver_client::{Commander, DeviceApiInfo, WwClient};
use ww_device::ws::{IoSocket, WsBuffers, WsConnection, ws_server};

/// URL path the simulated device serves the API at.
pub const WS_PATH: &str = "/ww";

/// TCP port the simulated device listens on by default.
pub const SIM_PORT: u16 = 8083;

/// Longest message either side sends.
const MAX_MESSAGE_LEN: usize = 1024;

/// The host side of a sensor node: the calls `ww_codegen!` generates for [`node_api::Node`] live on it.
pub struct Node {
    cmd: Commander,
}

impl WwClient for Node {
    fn default_config() -> ClientConfig {
        ClientConfig::new().usb_id(ww_usb_id::UsbId::new(0xc0de, 0xcafe))
    }

    fn try_from_cmd(cmd: Commander) -> Result<Self, wire_weaver_client::Error> {
        Ok(Self { cmd })
    }
}

impl Node {
    /// What the device said about itself when it connected.
    pub fn info(&self) -> DeviceApiInfo {
        self.cmd.info()
    }
}

mod api_client {
    wire_weaver::ww_codegen!(
        node_api :: Node for crate::Node,
        client = "std_client",
    );
}

/// Serves a sensor node to the WebSocket clients `incoming` yields, one at a time, until `stop`
/// resolves. The device's futures are not `Send`: run it on a current-thread runtime or in a `LocalSet`.
pub async fn simulated<I, S>(incoming: I, stop: impl Future<Output = ()>)
where
    I: Stream<Item = S> + Unpin,
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut device = Box::new(Device::boot().await);
    let conn = WsConnection::new(IoSocket::new(incoming));
    let mut buffers = Box::new(WsBuffers::<MAX_MESSAGE_LEN>::new());
    let mut server = ws_server(
        Device::link_config(),
        &conn,
        TokioClock::new(),
        &mut buffers,
    );
    node_device::serve(&mut server, &mut device, stop).await;
}
