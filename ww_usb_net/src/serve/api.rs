//! The WireWeaver server of the network's client: one at a time, over WebSocket or UDP, whichever comes first.
//!
//! While it is there, another WebSocket gets `503` and datagrams of others are dropped, see the crate's documentation
//! page for who takes over from whom.
//!
//! A client has its place for as long as it has a session: it is let go of when it disconnects, when nothing is heard
//! of it for [`LinkConfig::peer_timeout`], and when it starts no session within that time. UDP has no connection that
//! closes, and the one of a WebSocket stays open when the computer at its end is gone.

use super::hub::{Hub, Medium};
use super::udp::{UdpClient, UdpSink, UdpSource};
use super::ws::UpgradeSocket;
use crate::Addresses;
use cnt::cnt;
use core::mem::MaybeUninit;
use core::pin::pin;
use embassy_futures::select::{Either, select};
use embassy_net::udp::UdpSocket;
use embassy_time::{Duration, Instant, with_deadline};
#[cfg(any(feature = "arming", feature = "lifecycle"))]
use wire_weaver::lifecycle::{GoingDown, Start};
use wire_weaver::{EventWriter, WireWeaverAsyncApiBackend};
#[cfg(feature = "arming")]
use ww_device::arming::{Arms, WithArms};
#[cfg(feature = "lifecycle")]
use ww_device::lifecycle::{HoldTable, WithHolds};
use ww_device::timed::{NoTimed, TimedRequests};
use ww_device::ws::{WS_OVERHEAD, WsConnection, WsRx, WsTx};
use ww_device::ww_link::{Hello, UDP_MAX_DATAGRAM_LEN};
use ww_device::{
    DownReason, EmbassyClock, FramedRx, FramedTx, LinkConfig, LinkEvent, MessageRx, MessageTx,
    Priority, Ready, RxBuffer, Server, SessionEvent, Sink,
};

/// How long the server of armed levels tries to send a message, unless [`ApiServer::with_send_limit`] says otherwise.
#[cfg(feature = "arming")]
pub const SEND_LIMIT: core::time::Duration = core::time::Duration::from_millis(250);

/// The client is gone, or took nothing for 250 ms.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ClientGone;

/// Server of the network's client, `M` is the firmware's name for the medium. It makes room for the next client when
/// the session of this one is over.
///
/// `Q` is what the server asks beside the link, as in [`Server`]: the device's holds after `with_lifecycle` (feature
/// `lifecycle`), its armed levels after `with_arming` (feature `arming`), nothing by default.
pub struct ApiServer<M, Q = NoTimed>(Server<'static, ApiTx, ApiRx, EmbassyClock, M, 1, Q>);

impl<M: Copy, Q: TimedRequests> ApiServer<M, Q> {
    /// Whether the client's session is up.
    pub fn is_up(&self) -> bool {
        self.0.is_up()
    }

    /// Waits for something to [`handle`](Self::handle), see [`Server::wait`]. Cancel-safe.
    pub async fn wait(&mut self) -> Ready {
        self.0.wait().await
    }

    /// Does the work [`wait`](Self::wait) found, see [`Server::handle`].
    pub async fn handle<B: WireWeaverAsyncApiBackend<Medium = M>>(
        &mut self,
        ready: Ready,
        backend: &mut B,
    ) -> Option<SessionEvent> {
        // pinned here, so the future is in the caller's once
        let event = pin!(self.0.handle(ready, backend)).await;
        if let Some(event) = &event {
            self.0.rx_mut().session_changed(event.event);
        }
        event
    }

    /// Where events to the client go, see [`Server::sink`].
    pub fn sink(&mut self) -> EventWriter<'_, Sink<'_, 'static, ApiTx, EmbassyClock, (), 1>> {
        self.0.sink()
    }
}

#[cfg(feature = "lifecycle")]
impl<M: Copy> ApiServer<M> {
    /// Lets the network's client hold levels of the API with `holds`, a `static` of the firmware that every server of
    /// the device gets. The backend's `levels()` has to hand out the generated server; without it every hold is
    /// refused.
    ///
    /// A hold belongs to the program and not to its connection. It ends by its own time, with or without a client, and
    /// needs only the loop of [`wait`](Self::wait) and [`handle`](Self::handle). A program that connects again in time
    /// goes on with it, once the client before it is let go of, see the crate's documentation page.
    ///
    /// Every server with `holds` runs at one priority on one core, and a handler that waits holds up the safe state,
    /// see [`Server::with_lifecycle`].
    ///
    /// Call [`on_device_start`](ApiServer::on_device_start) before the loop, on one of the device's servers.
    ///
    /// # Panics
    ///
    /// When more async servers have `holds` than its `SERVERS`, 4 unless [`Holds`](ww_device::lifecycle::Holds) says
    /// otherwise: one too many would never be woken for a hold.
    pub fn with_lifecycle(self, holds: &'static dyn HoldTable) -> ApiServer<M, WithHolds<NoTimed>> {
        ApiServer(self.0.with_lifecycle(holds))
    }
}

#[cfg(feature = "arming")]
impl<M: Copy> ApiServer<M> {
    /// Lets the network's client arm levels of the API with `arms`, a `static` of the firmware that every server of the
    /// device gets. The backend's `levels()` has to hand out the generated server; without it every arming is refused.
    ///
    /// An arming belongs to the program and not to its connection. It ends by its own time, with or without a client,
    /// and needs only the loop of [`wait`](Self::wait) and [`handle`](Self::handle). A program that connects again in
    /// time goes on with its pings, once the client before it is let go of, see the crate's documentation page.
    ///
    /// A client that takes no data can hold up the safe values for [`SEND_LIMIT`], then it is let go of.
    /// [`with_send_limit`](Self::with_send_limit) sets another time.
    ///
    /// Every server with `arms` runs at one priority on one core, and a handler that waits holds up the safe values,
    /// see [`arming`](ww_device::arming).
    ///
    /// Call [`on_device_start`](ApiServer::on_device_start) before the loop, on one of the device's servers.
    ///
    /// # Panics
    ///
    /// When more than [`SERVERS_MAX`](ww_device::arming::SERVERS_MAX) servers have `arms`.
    pub fn with_arming<const PLACES: usize>(
        self,
        arms: &'static Arms<PLACES>,
    ) -> ApiServer<M, WithArms<NoTimed, PLACES>> {
        ApiServer(self.0.with_arming(arms).with_send_limit(SEND_LIMIT))
    }
}

#[cfg(feature = "arming")]
impl<M: Copy, Q: TimedRequests> ApiServer<M, Q> {
    /// Lets go of a client that doesn't take a message within `limit`. This time adds to the one that the safe values
    /// of an armed level take.
    #[must_use]
    pub fn with_send_limit(self, limit: core::time::Duration) -> Self {
        Self(self.0.with_send_limit(limit))
    }
}

/// What happens to the whole device, for a server with the table `$table` of its levels.
#[cfg(any(feature = "arming", feature = "lifecycle"))]
macro_rules! device_actions {
    ($(#[$cfg:meta])* [$($places:tt)*], $table:ty) => {
        /// What happens to the whole device.
        $(#[$cfg])*
        impl<M: Copy, Q: TimedRequests, $($places)*> ApiServer<M, $table> {
            /// The device started: writes the `start` values of every level, a parent's before its children's, and
            /// returns when they are written. Call it on one of the device's servers, before the loop and before any
            /// medium is up.
            ///
            /// Until then the levels are open. After [`on_going_down`](Self::on_going_down) without a restart (an
            /// update that failed) it opens them again.
            pub async fn on_device_start<B: WireWeaverAsyncApiBackend<Medium = M>>(
                &mut self,
                start: Start,
                backend: &mut B,
            ) {
                pin!(self.0.on_device_start(start, backend)).await;
            }

            /// The device is about to restart or lose power: takes every level from its program, brings it to its
            /// safe state, and returns when that is done, at the latest at the limits of their steps. Call it on one
            /// of the device's servers, before the reset.
            ///
            /// Nothing is received meanwhile, and the levels stay closed until
            /// [`on_device_start`](Self::on_device_start).
            pub async fn on_going_down<B: WireWeaverAsyncApiBackend<Medium = M>>(
                &mut self,
                why: GoingDown,
                backend: &mut B,
            ) {
                pin!(self.0.on_going_down(why, backend)).await;
            }
        }
    };
}

device_actions!(
    #[cfg(feature = "lifecycle")]
    [],
    WithHolds<Q>
);
device_actions!(#[cfg(feature = "arming")] [const PLACES: usize], WithArms<Q, PLACES>);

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
    let patience = link_config.peer_timeout;
    let patience = Duration::from_micros(u64::try_from(patience.as_micros()).unwrap_or(u64::MAX));
    let transport = &mut buffers.transport;
    let (tx, rx) = halves(hub, socket, addresses, patience, state, transport);
    let server = Server::new(
        link_config,
        tx,
        rx,
        EmbassyClock,
        &mut buffers.scratch,
        &mut buffers.event_scratch,
    );
    ApiServer(server.with_medium(medium))
}

pub(super) fn halves<const MESSAGE: usize, const WS: usize>(
    hub: &'static Hub,
    socket: UdpSocket<'static>,
    addresses: &Addresses,
    patience: Duration,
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
        udp_lost: 0,
        patience,
        session: Session::due_in(patience),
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
    /// Datagrams missing so far, by their frame counter.
    udp_lost: u32,
    /// How long a client may be without a session.
    patience: Duration,
    session: Session,
}

/// What the client has of a session.
#[derive(Copy, Clone)]
enum Session {
    /// None yet, it is let go of at this time.
    Due(Instant),
    Up,
    /// It is over, and so is the client's turn.
    Over,
}

impl Session {
    fn due_in(patience: Duration) -> Self {
        let now = Instant::now();
        Self::Due(now.checked_add(patience).unwrap_or(Instant::MAX))
    }
}

impl ApiRx {
    fn session_changed(&mut self, event: LinkEvent) {
        self.session = match event {
            LinkEvent::Up => Session::Up,
            // the same client starts again
            LinkEvent::Down(DownReason::NewSession) => Session::due_in(self.patience),
            LinkEvent::Down(_) => Session::Over,
        };
    }

    async fn receive(&mut self) -> Result<(), ClientGone> {
        match self.hub.active.get().ok_or(ClientGone)? {
            Medium::WebSocket => self.ws.wait_message().await.ok(),
            Medium::Udp => {
                let received = self.udp.wait_message().await.ok();
                self.count_lost();
                received
            }
        }
        .ok_or(ClientGone)
    }

    /// Counts the client's datagrams that never came: what tells a lost request from a lost answer.
    fn count_lost(&mut self) {
        let lost = self.udp.prefix_stats().lost;
        let more = lost.wrapping_sub(self.udp_lost);
        self.udp_lost = lost;
        if more > 0 {
            cnt!(udp_lost: u32 += more);
        }
    }
}

impl MessageRx for ApiRx {
    type Error = ClientGone;
    type Key = ();

    async fn wait_message(&mut self) -> Result<(), ClientGone> {
        match self.session {
            Session::Up => self.receive().await,
            // looked at first: messages that start no session don't keep the place
            Session::Due(at) if Instant::now() < at => {
                match with_deadline(at, self.receive()).await {
                    Ok(received) => received,
                    Err(_late) => {
                        cnt!(net_no_session: u32);
                        Err(ClientGone)
                    }
                }
            }
            Session::Due(_) => {
                cnt!(net_no_session: u32);
                Err(ClientGone)
            }
            Session::Over => Err(ClientGone),
        }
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
        self.session = Session::due_in(self.patience);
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
