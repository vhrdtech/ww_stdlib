//! The UDP client: who it is, and what is heard of others.
//!
//! Only the computer at the other end is heard, and of it one port at a time. A client starts with the frozen hello
//! of link setup, checked by its CRC; anything else from a port that is not the client's is dropped. A hello from
//! another port takes the place of the client before it, which is most likely the same program restarted.

use super::SEND_TIMEOUT;
use super::api::ClientGone;
use super::quiet::Waiting;
use cnt::cnt;
use core::cell::Cell;
use core::future::poll_fn;
use core::task::{Context, Poll};
use embassy_net::udp::{RecvError, UdpMetadata, UdpSocket};
use embassy_net::{IpAddress, IpEndpoint, Ipv4Address};
use embassy_time::with_timeout;
use ww_device::ww_link::hello::HELLO_FRAME_MAX;
use ww_device::ww_link::{Framing, UDP_MAX_DATAGRAM_LEN, UdpFraming};
use ww_device::{PacketSink, PacketSource};

/// A client's first datagram, kept until the API server reads it.
#[derive(Copy, Clone)]
struct Start {
    from: IpEndpoint,
    bytes: [u8; HELLO_FRAME_MAX],
    len: usize,
}

impl Start {
    /// `None` for a datagram that starts no client.
    fn new(datagram: &[u8], from: IpEndpoint) -> Option<Self> {
        UdpFraming::find_hello(datagram)?;
        let mut bytes = [0; HELLO_FRAME_MAX];
        bytes.get_mut(..datagram.len())?.copy_from_slice(datagram);
        Some(Self {
            from,
            bytes,
            len: datagram.len(),
        })
    }

    fn bytes(&self) -> &[u8] {
        self.bytes.get(..self.len).unwrap_or(&[])
    }
}

/// The socket and its client.
pub(super) struct UdpClient {
    socket: UdpSocket<'static>,
    host: IpAddress,
    peer: Cell<Option<IpEndpoint>>,
    start: Cell<Option<Start>>,
    waiting: Waiting<()>,
}

impl UdpClient {
    /// `host` is the one address that is heard.
    pub fn new(socket: UdpSocket<'static>, host: [u8; 4]) -> Self {
        Self {
            socket,
            host: Ipv4Address::from(host).into(),
            peer: Cell::new(None),
            start: Cell::new(None),
            waiting: Waiting::new(),
        }
    }

    fn poll_receive(
        &self,
        buf: &mut [u8],
        cx: &mut Context<'_>,
    ) -> Poll<Result<(usize, UdpMetadata), RecvError>> {
        if !self.socket.may_recv() && self.waiting.is_quiet(cx.waker(), &()) {
            return Poll::Pending;
        }
        let received = self.socket.poll_recv_from(buf, cx);
        if received.is_pending() {
            self.waiting.found_nothing(cx.waker(), ());
        } else {
            self.waiting.clear();
        }
        received
    }

    /// The next datagram of the host. Cancel-safe.
    async fn receive(&self, buf: &mut [u8]) -> (usize, IpEndpoint) {
        loop {
            match poll_fn(|cx| self.poll_receive(buf, cx)).await {
                Ok((len, meta)) if meta.endpoint.addr == self.host => return (len, meta.endpoint),
                Ok(_) => {
                    cnt!(udp_foreign: u32);
                }
                Err(RecvError::Truncated) => {
                    cnt!(udp_too_long: u32);
                }
            }
        }
    }

    /// Drops the datagrams that came while a WebSocket client was served: whoever sent them has given up, or asks
    /// again.
    pub async fn drop_waiting(&self) {
        self.start.set(None);
        let mut buf = [0; 1];
        // no more than the socket holds, so a sender that goes on can't keep this going
        for _ in 0..self.socket.packet_recv_capacity() {
            let dropped =
                poll_fn(|cx| Poll::Ready(self.poll_receive(&mut buf, cx).is_ready())).await;
            if !dropped {
                break;
            }
            cnt!(udp_while_ws: u32);
        }
    }
}

/// Another client has started, or none has.
#[derive(Debug)]
pub(super) struct PeerChanged;

/// The receiving half.
pub(super) struct UdpSource(pub &'static UdpClient);

impl PacketSource for UdpSource {
    type Error = PeerChanged;
    type Framing = UdpFraming;
    type Key = ();

    fn max_packet_len(&self) -> usize {
        UDP_MAX_DATAGRAM_LEN
    }

    async fn read_packet(&mut self, buf: &mut [u8]) -> Result<(usize, ()), PeerChanged> {
        let client = self.0;
        if let Some(start) = client.start.take() {
            let bytes = start.bytes();
            // the framer's buffer holds a whole datagram, which is longer
            let to = buf.get_mut(..bytes.len()).ok_or(PeerChanged)?;
            to.copy_from_slice(bytes);
            return Ok((bytes.len(), ()));
        }
        loop {
            let (len, from) = client.receive(buf).await;
            if client.peer.get() == Some(from) {
                return Ok((len, ()));
            }
            if let Some(start) = buf.get(..len).and_then(|d| Start::new(d, from)) {
                client.start.set(Some(start));
                return Err(PeerChanged);
            }
            cnt!(udp_other_port: u32);
        }
    }

    async fn wait_connected(&mut self) {
        let client = self.0;
        client.peer.set(None);
        let start = loop {
            if let Some(start) = client.start.get() {
                break start;
            }
            // longer datagrams start no client and are dropped by `receive`
            let mut buf = [0; HELLO_FRAME_MAX];
            let (len, from) = client.receive(&mut buf).await;
            client
                .start
                .set(buf.get(..len).and_then(|d| Start::new(d, from)));
        };
        client.peer.set(Some(start.from));
    }
}

/// The sending half.
pub(super) struct UdpSink(pub &'static UdpClient);

impl PacketSink for UdpSink {
    type Error = ClientGone;
    type Framing = UdpFraming;
    type Key = ();

    fn switch_to(&mut self, _to: ()) {}

    async fn write_packet(&mut self, packet: &[u8]) -> Result<(), ClientGone> {
        let to = self.0.peer.get().ok_or(ClientGone)?;
        if let Ok(Ok(())) = with_timeout(SEND_TIMEOUT, self.0.socket.send_to(packet, to)).await {
            Ok(())
        } else {
            cnt!(udp_send_errors: u32, warn);
            Err(ClientGone)
        }
    }
}
