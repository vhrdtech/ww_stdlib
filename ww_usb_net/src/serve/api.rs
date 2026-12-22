//! The WireWeaver server of the network's client: one at a time, over WebSocket or UDP, whichever comes first.
//!
//! While it is there, another WebSocket gets `503` and datagrams of others are dropped, see the crate's documentation
//! page for who takes over from whom.

use super::hub::{Hub, Medium};
use super::udp::{UdpClient, UdpSink, UdpSource};
use super::ws::UpgradeSocket;
use crate::Addresses;
use core::mem::MaybeUninit;
use embassy_futures::select::{Either, select};
use embassy_net::udp::UdpSocket;
use ww_device::ws::{WS_OVERHEAD, WsConnection, WsRx, WsTx};
use ww_device::ww_link::{Hello, UDP_MAX_DATAGRAM_LEN};
use ww_device::{
    EmbassyClock, FramedRx, FramedTx, LinkConfig, MessageRx, MessageTx, Priority, RxBuffer, Server,
};

/// The client is gone, or took nothing for 250 ms.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ClientGone;

/// Server of the network's client, `M` is the firmware's name for the medium.
pub type ApiServer<M> = Server<'static, ApiTx, ApiRx, EmbassyClock, M>;

/// Length of a WebSocket buffer for messages of up to `max_message_len`, the `WS` of [`ApiBuffers`].
pub const fn ws_buffer_len(max_message_len: usize) -> usize {
    max_message_len + WS_OVERHEAD
}

/// The buffers of [`server`], for a `static`: messages of up to `MESSAGE` bytes, `WS` is [`ws_buffer_len`] of it. All
/// of it is zeros at first, as in [`Buffers`](super::Buffers).
///
/// Takes `3 * MESSAGE + 2 * WS + 2 * UDP_MAX_DATAGRAM_LEN` bytes.
pub struct ApiBuffers<const MESSAGE: usize, const WS: usize> {
    transport: TransportBuffers<MESSAGE, WS>,
    /// Replies and link messages
    scratch: [u8; MESSAGE],
    /// Events sent from handlers and through the server's sink
    event_scratch: [u8; MESSAGE],
}

impl<const MESSAGE: usize, const WS: usize> ApiBuffers<MESSAGE, WS> {
    pub const fn new() -> Self {
        Self {
            transport: TransportBuffers::new(),
            scratch: [0; MESSAGE],
            event_scratch: [0; MESSAGE],
        }
    }
}

impl<const MESSAGE: usize, const WS: usize> Default for ApiBuffers<MESSAGE, WS> {
    fn default() -> Self {
        Self::new()
    }
}

/// The buffers of both media.
pub(super) struct TransportBuffers<const MESSAGE: usize, const WS: usize> {
    ws_rx: [u8; WS],
    ws_tx: [u8; WS],
    udp_rx: RxBuffer<UDP_MAX_DATAGRAM_LEN, MESSAGE>,
    udp_tx: [u8; UDP_MAX_DATAGRAM_LEN],
}

impl<const MESSAGE: usize, const WS: usize> TransportBuffers<MESSAGE, WS> {
    pub const fn new() -> Self {
        const {
            assert!(WS == ws_buffer_len(MESSAGE), "WS is ws_buffer_len(MESSAGE)");
        }
        Self {
            ws_rx: [0; WS],
            ws_tx: [0; WS],
            udp_rx: RxBuffer::new(),
            udp_tx: [0; UDP_MAX_DATAGRAM_LEN],
        }
    }
}

/// What both halves of [`server`]'s transport share, for a `static`.
pub struct ApiState {
    ws: MaybeUninit<WsConnection<UpgradeSocket>>,
    udp: MaybeUninit<UdpClient>,
}

impl ApiState {
    pub const fn new() -> Self {
        Self {
            ws: MaybeUninit::uninit(),
            udp: MaybeUninit::uninit(),
        }
    }
}

impl Default for ApiState {
    fn default() -> Self {
        Self::new()
    }
}

/// Makes the server of the unit at `addresses`, on the socket [`Sockets::api`](super::Sockets::api).
pub fn server<M: Copy, const MESSAGE: usize, const WS: usize>(
    link_config: LinkConfig<'static>,
    medium: M,
    hub: &'static Hub,
    socket: UdpSocket<'static>,
    addresses: &Addresses,
    state: &'static mut ApiState,
    buffers: &'static mut ApiBuffers<MESSAGE, WS>,
) -> ApiServer<M> {
    let (tx, rx) = halves(hub, socket, addresses, state, &mut buffers.transport);
    Server::new(
        link_config,
        tx,
        rx,
        EmbassyClock,
        &mut buffers.scratch,
        &mut buffers.event_scratch,
    )
    .with_medium(medium)
}

pub(super) fn halves<const MESSAGE: usize, const WS: usize>(
    hub: &'static Hub,
    socket: UdpSocket<'static>,
    addresses: &Addresses,
    state: &'static mut ApiState,
    buffers: &'static mut TransportBuffers<MESSAGE, WS>,
) -> (ApiTx, ApiRx) {
    let ws: &'static _ = state.ws.write(WsConnection::new(UpgradeSocket::new(hub)));
    let udp: &'static _ = state.udp.write(UdpClient::new(socket, addresses.host));
    let tx = ApiTx {
        hub,
        ws: WsTx::new(ws, &mut buffers.ws_tx),
        udp: FramedTx::new(UdpSink(udp), &mut buffers.udp_tx),
    };
    let rx = ApiRx {
        hub,
        ws: WsRx::new(ws, &mut buffers.ws_rx),
        udp: FramedRx::new(
            UdpSource(udp),
            buffers.udp_rx.assembly_buf(UDP_MAX_DATAGRAM_LEN),
        ),
        client: udp,
    };
    (tx, rx)
}

/// The sending half of the client's transport.
pub struct ApiTx {
    hub: &'static Hub,
    ws: WsTx<'static, UpgradeSocket>,
    udp: FramedTx<'static, UdpSink>,
}

impl MessageTx for ApiTx {
    type Error = ClientGone;
    type Key = ();
    type PeerState = ();

    fn switch_to(&mut self, _to: (), _state: ()) {}

    async fn write_message(
        &mut self,
        kind: u8,
        priority: Priority,
        message: &[u8],
    ) -> Result<(), ClientGone> {
        match self.hub.active.get().ok_or(ClientGone)? {
            Medium::WebSocket => self.ws.write_message(kind, priority, message).await.ok(),
            Medium::Udp => self.udp.write_message(kind, priority, message).await.ok(),
        }
        .ok_or(ClientGone)
    }

    async fn flush(&mut self) -> Result<(), ClientGone> {
        match self.hub.active.get().ok_or(ClientGone)? {
            Medium::WebSocket => self.ws.flush().await.ok(),
            Medium::Udp => self.udp.flush().await.ok(),
        }
        .ok_or(ClientGone)
    }

    fn reset(&mut self) {
        self.ws.reset();
        self.udp.reset();
    }

    fn new_session(&mut self) {
        self.ws.new_session();
        self.udp.new_session();
    }

    async fn write_hello(&mut self, hello: &Hello) -> Result<(), ClientGone> {
        match self.hub.active.get().ok_or(ClientGone)? {
            Medium::WebSocket => self.ws.write_hello(hello).await.ok(),
            Medium::Udp => self.udp.write_hello(hello).await.ok(),
        }
        .ok_or(ClientGone)
    }
}

/// The receiving half of the client's transport.
pub struct ApiRx {
    hub: &'static Hub,
    ws: WsRx<'static, UpgradeSocket>,
    udp: FramedRx<'static, UdpSource>,
    client: &'static UdpClient,
}

impl MessageRx for ApiRx {
    type Error = ClientGone;
    type Key = ();

    async fn wait_message(&mut self) -> Result<(), ClientGone> {
        match self.hub.active.get().ok_or(ClientGone)? {
            Medium::WebSocket => self.ws.wait_message().await.ok(),
            Medium::Udp => self.udp.wait_message().await.ok(),
        }
        .ok_or(ClientGone)
    }

    fn message(&self) -> Option<((), u8, &[u8])> {
        match self.hub.active.get()? {
            Medium::WebSocket => self.ws.message(),
            Medium::Udp => self.udp.message(),
        }
    }

    fn consume(&mut self) {
        match self.hub.active.get() {
            Some(Medium::WebSocket) => self.ws.consume(),
            Some(Medium::Udp) => self.udp.consume(),
            None => {}
        }
    }

    async fn wait_connected(&mut self) {
        // `None` when this wait was cancelled and starts again: a client's start that came meanwhile is kept
        if self.hub.active.take() == Some(Medium::WebSocket) {
            self.client.drop_waiting().await;
        }
        // The WebSocket first: its wait also lets go of the client before. Once it has an upgrade it is done in the
        // same poll (the head is at hand, the send buffer empty), so UDP never cuts a handshake in two.
        let medium = match select(self.ws.wait_connected(), self.udp.wait_connected()).await {
            Either::First(()) => Medium::WebSocket,
            Either::Second(()) => Medium::Udp,
        };
        self.hub.start(medium);
    }

    fn reset(&mut self) {
        self.ws.reset();
        self.udp.reset();
    }

    fn max_message_len(&self) -> usize {
        self.ws.max_message_len().min(self.udp.max_message_len())
    }
}
