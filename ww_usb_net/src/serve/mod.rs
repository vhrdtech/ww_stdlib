//! The servers on an `embassy-net` stack: DHCP, the start page and the WireWeaver API over WebSocket and UDP.
//!
//! A firmware brings the network device and the tasks:
//!
//! 1. `embassy_net::new` with [`stack_config`] and `StackResources<`[`SOCKETS`]`>`;
//! 2. [`Buffers::sockets`] opens the sockets;
//! 3. a task per socket: [`dhcp()`] and [`HTTP_SOCKETS`] times [`http()`];
//! 4. [`api::server`] makes the `ww_device` server of the network's client, which the firmware's event loop runs
//!    beside the USB one.
//!
//! The device gives out no router and no DNS server and has no route of its own out of the subnet, so nothing beyond
//! the computer gets an answer. Everything received is untrusted: buffers have fixed sizes, every wait on the other
//! end has a limit, what doesn't fit or isn't expected is counted and dropped.

pub mod api;
mod hub;
mod quiet;
#[cfg(test)]
mod tests;
mod udp;
mod web;
mod ws;

pub use hub::Hub;
pub use web::http;

use crate::{Addresses, PREFIX_LEN, UDP_PORT, dhcp};
use cnt::cnt;
use embassy_net::tcp::TcpSocket;
use embassy_net::udp::{BindError, PacketMetadata, UdpSocket};
use embassy_net::{
    Config, IpEndpoint, IpListenEndpoint, Ipv4Address, Ipv4Cidr, Stack, StaticConfigV4,
};
use embassy_time::{Duration, with_timeout};
use ww_device::ww_link::UDP_MAX_DATAGRAM_LEN;

/// Connections served at a time on port 80: one can carry the API while the page is loaded over the other.
pub const HTTP_SOCKETS: usize = 2;
/// Sockets of the stack: HTTP, UDP and DHCP.
pub const SOCKETS: usize = HTTP_SOCKETS + 2;

/// Datagrams waiting at once: link setup is two small ones in a row.
const UDP_RX_COUNT: usize = 4;
const UDP_TX_COUNT: usize = 2;
const DHCP_RX_COUNT: usize = 2;
/// A client that takes nothing for this long is dropped: the server task waits for it, and serves the USB client
/// too.
const SEND_TIMEOUT: Duration = Duration::from_millis(250);

/// The device's one address, without a router or a DNS server.
pub fn stack_config(addresses: &Addresses) -> Config {
    Config::ipv4_static(StaticConfigV4 {
        address: Ipv4Cidr::new(Ipv4Address::from(addresses.device), PREFIX_LEN),
        gateway: None,
        dns_servers: Default::default(),
    })
}

/// Buffers of the sockets, for a `static`. All of it is zeros at first, so it takes no flash and can be in zeroed RAM
/// outside of `.bss`.
///
/// `TCP_TX` of two full segments (2920) lets one be under way while the next is filled. `UDP` is the room for
/// datagrams each way, at least one of `UDP_MAX_DATAGRAM_LEN`.
pub struct Buffers<const TCP_TX: usize, const TCP_RX: usize, const UDP: usize> {
    tcp_rx: [[u8; TCP_RX]; HTTP_SOCKETS],
    tcp_tx: [[u8; TCP_TX]; HTTP_SOCKETS],
    udp_rx: [u8; UDP],
    udp_tx: [u8; UDP],
    dhcp_rx: [u8; dhcp::REQUEST_MAX],
    dhcp_tx: [u8; dhcp::ANSWER_LEN],
}

/// Where the datagrams in [`Buffers`] start and whom they are from, for a `static`. Apart from them because this is
/// not zeros at first.
pub struct Metadata {
    udp_rx: [PacketMetadata; UDP_RX_COUNT],
    udp_tx: [PacketMetadata; UDP_TX_COUNT],
    dhcp_rx: [PacketMetadata; DHCP_RX_COUNT],
    dhcp_tx: [PacketMetadata; 1],
}

impl Metadata {
    pub const fn new() -> Self {
        Self {
            udp_rx: [PacketMetadata::EMPTY; UDP_RX_COUNT],
            udp_tx: [PacketMetadata::EMPTY; UDP_TX_COUNT],
            dhcp_rx: [PacketMetadata::EMPTY; DHCP_RX_COUNT],
            dhcp_tx: [PacketMetadata::EMPTY; 1],
        }
    }
}

impl Default for Metadata {
    fn default() -> Self {
        Self::new()
    }
}

/// The sockets of the interface, each for its server.
pub struct Sockets {
    /// For [`http()`], one each.
    pub http: [TcpSocket<'static>; HTTP_SOCKETS],
    /// For [`api::server`].
    pub api: UdpSocket<'static>,
    /// For [`dhcp()`].
    pub dhcp: UdpSocket<'static>,
}

impl<const TCP_TX: usize, const TCP_RX: usize, const UDP: usize> Buffers<TCP_TX, TCP_RX, UDP> {
    pub const fn new() -> Self {
        const {
            assert!(
                UDP >= UDP_MAX_DATAGRAM_LEN,
                "the UDP buffers hold a whole datagram"
            );
        }
        Self {
            tcp_rx: [[0; TCP_RX]; HTTP_SOCKETS],
            tcp_tx: [[0; TCP_TX]; HTTP_SOCKETS],
            udp_rx: [0; UDP],
            udp_tx: [0; UDP],
            dhcp_rx: [0; dhcp::REQUEST_MAX],
            dhcp_tx: [0; dhcp::ANSWER_LEN],
        }
    }

    /// Opens the sockets of a unit on its `stack`.
    pub fn sockets(
        &'static mut self,
        metadata: &'static mut Metadata,
        stack: Stack<'static>,
        addresses: &Addresses,
    ) -> Result<Sockets, BindError> {
        let mut dhcp = UdpSocket::new(
            stack,
            &mut metadata.dhcp_rx,
            &mut self.dhcp_rx,
            &mut metadata.dhcp_tx,
            &mut self.dhcp_tx,
        );
        dhcp.bind(dhcp::SERVER_PORT)?;
        let mut api = UdpSocket::new(
            stack,
            &mut metadata.udp_rx,
            &mut self.udp_rx,
            &mut metadata.udp_tx,
            &mut self.udp_tx,
        );
        api.bind(IpListenEndpoint {
            addr: Some(Ipv4Address::from(addresses.device).into()),
            port: UDP_PORT,
        })?;
        let [rx0, rx1] = &mut self.tcp_rx;
        let [tx0, tx1] = &mut self.tcp_tx;
        let http = [
            TcpSocket::new(stack, rx0, tx0),
            TcpSocket::new(stack, rx1, tx1),
        ];
        Ok(Sockets { http, api, dhcp })
    }
}

impl<const TCP_TX: usize, const TCP_RX: usize, const UDP: usize> Default
    for Buffers<TCP_TX, TCP_RX, UDP>
{
    fn default() -> Self {
        Self::new()
    }
}

/// Gives the computer its address.
///
/// Answers go to everyone on the link, as a client without an address needs: that is the computer alone.
pub async fn dhcp(mut socket: UdpSocket<'static>, addresses: Addresses) -> ! {
    let config = dhcp::Config {
        server: addresses.device,
        client: addresses.host,
        prefix_len: PREFIX_LEN,
    };
    let client = IpEndpoint::new(Ipv4Address::BROADCAST.into(), dhcp::CLIENT_PORT);
    loop {
        let answer = socket
            .recv_from_with(|request, _| dhcp::answer(request, &config))
            .await;
        let Some(answer) = answer else {
            // a release, an information request, or no DHCP at all
            cnt!(dhcp_ignored: u32);
            continue;
        };
        if let Ok(Ok(())) = with_timeout(SEND_TIMEOUT, socket.send_to(&answer, client)).await {
            cnt!(dhcp_answers: u32);
        } else {
            // the client asks again
            cnt!(dhcp_send_errors: u32, warn);
        }
    }
}
