//! The servers against a computer's IP stack, over a cable of memory: DHCP, the page, who gets in, and which client
//! has the API.

use super::api::{ApiRx, ApiState, ApiTx, TransportBuffers, halves, ws_buffer_len};
use super::hub::Medium;
use super::{Buffers, HTTP_SOCKETS, Hub, Metadata, SOCKETS, dhcp, http, stack_config};
use crate::page::Page;
use crate::{Addresses, HTTP_PORT, UDP_PORT};
use core::task::Context;
use embassy_futures::block_on;
use embassy_futures::join::join;
use embassy_futures::select::{select, select4};
use embassy_net::tcp::TcpSocket;
use embassy_net::udp::{PacketMetadata, UdpSocket};
use embassy_net::{Config, Ipv4Address, Ipv4Cidr, Stack, StackResources, StaticConfigV4};
use embassy_net_driver::{Capabilities, Driver, HardwareAddress, LinkState, RxToken, TxToken};
use embassy_time::{Duration, Timer, with_timeout};
use std::boxed::Box;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::format;
use std::rc::Rc;
use std::string::String;
use std::vec;
use std::vec::Vec;
use ww_device::ww_link::Hello;
use ww_device::ww_link::hello::{Role, udp};
use ww_device::{MessageRx, MessageTx, Priority};

const UID: [u8; 12] = *b"unit under t";
const MESSAGE: usize = 512;
/// A whole test; every wait in it is shorter.
const TEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Long enough for an answer that must not come.
const SILENCE: Duration = Duration::from_millis(300);

static PAGE: Page = Page {
    name: "Thing",
    noun: "gadget",
    docs: "https://example.com/",
    app: "thing-1.2",
    tool: "thingctl",
};

type Frames = Rc<RefCell<VecDeque<Vec<u8>>>>;

/// One end of a cable. Both stacks are polled all the time, so nothing is woken.
struct Cable {
    rx: Frames,
    tx: Frames,
    mac: [u8; 6],
}

struct Received(Vec<u8>);
struct Sending(Frames);

impl RxToken for Received {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(mut self, f: F) -> R {
        f(&mut self.0)
    }
}

impl TxToken for Sending {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut frame = vec![0; len];
        let result = f(&mut frame);
        self.0.borrow_mut().push_back(frame);
        result
    }
}

impl Driver for Cable {
    type RxToken<'a> = Received;
    type TxToken<'a> = Sending;

    fn receive(&mut self, _cx: &mut Context<'_>) -> Option<(Received, Sending)> {
        let frame = self.rx.borrow_mut().pop_front()?;
        Some((Received(frame), Sending(self.tx.clone())))
    }

    fn transmit(&mut self, _cx: &mut Context<'_>) -> Option<Sending> {
        Some(Sending(self.tx.clone()))
    }

    fn link_state(&mut self, _cx: &mut Context<'_>) -> LinkState {
        LinkState::Up
    }

    fn capabilities(&self) -> Capabilities {
        let mut capabilities = Capabilities::default();
        capabilities.max_transmission_unit = 1514;
        capabilities
    }

    fn hardware_address(&self) -> HardwareAddress {
        HardwareAddress::Ethernet(self.mac)
    }
}

/// The computer's side of a test.
struct Computer {
    stack: Stack<'static>,
    hub: &'static Hub,
    addresses: Addresses,
}

fn leak<T>(value: T) -> &'static mut T {
    Box::leak(Box::new(value))
}

fn static_config(address: [u8; 4], prefix_len: u8) -> Config {
    Config::ipv4_static(StaticConfigV4 {
        address: Ipv4Cidr::new(Ipv4Address::from(address), prefix_len),
        gateway: None,
        dns_servers: Default::default(),
    })
}

/// Answers every message with itself, as the API server would with something better.
async fn echo((mut tx, mut rx): (ApiTx, ApiRx)) -> ! {
    loop {
        rx.wait_connected().await;
        rx.reset();
        tx.reset();
        while rx.wait_message().await.is_ok() {
            let ((), kind, message) = rx.message().unwrap();
            let message = message.to_vec();
            rx.consume();
            let sent = tx.write_message(kind, Priority::NORMAL, &message).await;
            if sent.is_err() || tx.flush().await.is_err() {
                break;
            }
        }
    }
}

/// Runs `test` on a computer that is set up by `config`, plugged into a device.
fn plugged_in(config: impl FnOnce(&Addresses) -> Config, test: impl AsyncFnOnce(Computer)) {
    let addresses = Addresses::from_uid(&UID);
    let (to_device, to_host) = (Frames::default(), Frames::default());
    let device_end = Cable {
        rx: to_device.clone(),
        tx: to_host.clone(),
        mac: addresses.device_mac,
    };
    let host_end = Cable {
        rx: to_host,
        tx: to_device,
        mac: addresses.host_mac,
    };
    let (device, mut device_runner) = embassy_net::new(
        device_end,
        stack_config(&addresses),
        leak(StackResources::<SOCKETS>::new()),
        1,
    );
    let (host, mut host_runner) = embassy_net::new(
        host_end,
        config(&addresses),
        leak(StackResources::<8>::new()),
        2,
    );

    let hub: &'static Hub = leak(Hub::new());
    let buffers = leak(Buffers::<2920, 1024, 1452>::new());
    let metadata = leak(Metadata::new());
    let sockets = buffers.sockets(metadata, device, &addresses).unwrap();
    let transport = leak(TransportBuffers::<MESSAGE, { ws_buffer_len(MESSAGE) }>::new());
    let state = leak(ApiState::new());
    let api = echo(halves(hub, sockets.api, &addresses, state, transport));
    let [first, second] = sockets.http;
    let web = join(
        http(0, first, hub, addresses.device, &PAGE),
        http(1, second, hub, addresses.device, &PAGE),
    );
    let device_side = select4(device_runner.run(), dhcp(sockets.dhcp, addresses), web, api);
    let computer = Computer {
        stack: host,
        hub,
        addresses,
    };
    let test = async {
        with_timeout(TEST_TIMEOUT, test(computer))
            .await
            .expect("the test ends in time");
    };
    block_on(select(select(device_side, host_runner.run()), test));
}

fn with_address(test: impl AsyncFnOnce(Computer)) {
    plugged_in(|a| static_config(a.host, crate::PREFIX_LEN), test);
}

impl Computer {
    fn device(&self) -> Ipv4Address {
        Ipv4Address::from(self.addresses.device)
    }

    async fn connect(&self) -> TcpSocket<'static> {
        let mut socket = TcpSocket::new(self.stack, leak([0; 4096]), leak([0; 1024]));
        socket.connect((self.device(), HTTP_PORT)).await.unwrap();
        socket
    }

    /// The answer to `request`, up to the end of the connection.
    async fn ask(&self, request: &str) -> String {
        let mut socket = self.connect().await;
        send(&mut socket, request.as_bytes()).await;
        let mut answer = Vec::new();
        let mut buf = [0; 512];
        while let Ok(n @ 1..) = socket.read(&mut buf).await {
            answer.extend_from_slice(&buf[..n]);
        }
        socket.close();
        socket.flush().await.unwrap();
        String::from_utf8(answer).unwrap()
    }

    fn upgrade(&self, origin: &str) -> String {
        format!(
            "GET /ww HTTP/1.1\r\nHost: {}\r\n{origin}Upgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
            self.device()
        )
    }

    /// A WebSocket client of the API.
    async fn websocket(&self) -> TcpSocket<'static> {
        let mut socket = self.connect().await;
        send(&mut socket, self.upgrade("").as_bytes()).await;
        let mut head = [0; 129];
        read_exact(&mut socket, &mut head).await;
        assert!(head.starts_with(b"HTTP/1.1 101 "));
        // the key of RFC 6455's example and its answer
        let answer = b"s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n";
        assert!(head.ends_with(answer), "{:?}", head.escape_ascii());
        socket
    }

    fn udp(&self, port: u16) -> UdpSocket<'static> {
        let mut socket = UdpSocket::new(
            self.stack,
            leak([PacketMetadata::EMPTY; 4]),
            leak([0; 2048]),
            leak([PacketMetadata::EMPTY; 4]),
            leak([0; 2048]),
        );
        socket.bind(port).unwrap();
        socket
    }

    async fn send_udp(&self, socket: &UdpSocket<'static>, datagram: &[u8]) {
        let to = (self.device(), UDP_PORT);
        socket.send_to(datagram, to).await.unwrap();
    }

    fn medium(&self) -> Option<Medium> {
        self.hub.active.get()
    }
}

async fn send(socket: &mut TcpSocket<'static>, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        let n = socket.write(bytes).await.unwrap();
        bytes = &bytes[n..];
    }
}

async fn read_exact(socket: &mut TcpSocket<'static>, mut buf: &mut [u8]) {
    while !buf.is_empty() {
        let n = socket.read(buf).await.unwrap();
        assert_ne!(n, 0, "the connection ended early");
        buf = &mut buf[n..];
    }
}

fn hello() -> [u8; udp::FRAME_LEN] {
    udp::frame(&Hello::new(Role::Host, 1, 0x1234))
}

async fn answered(socket: &UdpSocket<'static>) -> bool {
    let mut buf = [0; 1500];
    with_timeout(SILENCE, socket.recv_from(&mut buf))
        .await
        .is_ok()
}

/// A binary frame of a client with the mask 0, which leaves the payload as it is.
fn frame(kind: u8, message: &[u8]) -> Vec<u8> {
    let len = u8::try_from(message.len() + 1).unwrap();
    assert!(len < 126, "a short frame");
    let mut frame = vec![0x82, 0x80 | len, 0, 0, 0, 0, kind];
    frame.extend_from_slice(message);
    frame
}

/// `message` goes there and back.
async fn echoes(socket: &mut TcpSocket<'static>, message: &[u8]) {
    send(socket, &frame(9, message)).await;
    let mut back = vec![0; message.len() + 3];
    read_exact(socket, &mut back).await;
    assert_eq!(&back[2..], &frame(9, message)[6..]);
}

#[test]
fn dhcp_gives_the_computer_its_address_and_nothing_else() {
    plugged_in(
        |_| Config::dhcpv4(Default::default()),
        async |pc| {
            pc.stack.wait_config_up().await;
            let config = pc.stack.config_v4().unwrap();
            let host = Ipv4Address::from(pc.addresses.host);
            assert_eq!(config.address, Ipv4Cidr::new(host, 30));
            assert_eq!(config.gateway, None);
            assert!(config.dns_servers.is_empty());
        },
    );
}

#[test]
fn the_page_is_served_whole() {
    with_address(async |pc| {
        let request = |method| format!("{method} / HTTP/1.1\r\nHost: {}\r\n\r\n", pc.device());
        let answer = pc.ask(&request("GET")).await;
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("HTTP/1.1 200 OK\r\n"));
        assert_eq!(body, PAGE.parts().collect::<String>());
        let answer = pc.ask(&request("HEAD")).await;
        assert_eq!(answer, crate::page::HEADERS);
    });
}

#[test]
fn a_foreign_web_page_does_not_get_in() {
    with_address(async |pc| {
        for (request, why) in [
            (
                "GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n".into(),
                "Host of the page",
            ),
            (
                pc.upgrade("")
                    .replace(&format!("{}", pc.device()), "evil.example"),
                "Host of an upgrade",
            ),
            (pc.upgrade("Origin: https://evil.example\r\n"), "Origin"),
            (
                pc.upgrade("Origin: null\r\n"),
                "Origin of a sandboxed frame",
            ),
        ] {
            let answer = pc.ask(&request).await;
            assert!(answer.starts_with("HTTP/1.1 403 "), "{why}: {answer}");
        }
        assert_eq!(pc.medium(), None);
    });
}

#[test]
fn a_websocket_client_has_the_api_to_itself() {
    with_address(async |pc| {
        let mut first = pc.websocket().await;
        echoes(&mut first, b"abc").await;

        let answer = pc.ask(&pc.upgrade("")).await;
        assert!(answer.starts_with("HTTP/1.1 503 "), "{answer}");
        let udp = pc.udp(5000);
        pc.send_udp(&udp, &hello()).await;
        assert!(!answered(&udp).await, "UDP waits for the WebSocket to end");
        echoes(&mut first, b"still there").await;

        first.close();
        while pc.medium().is_some() {
            Timer::after_millis(1).await;
        }
        assert!(!answered(&udp).await, "the old hello is dropped");
        pc.send_udp(&udp, &hello()).await;
        assert!(answered(&udp).await);
    });
}

#[test]
fn a_websocket_reopens_right_after_it_closed() {
    with_address(async |pc| {
        for round in 0..5u8 {
            let mut socket = pc.websocket().await;
            echoes(&mut socket, &[round]).await;
            socket.close();
            socket.flush().await.unwrap();
        }
    });
}

#[test]
fn a_udp_client_starts_with_a_hello_only() {
    with_address(async |pc| {
        let udp = pc.udp(5000);
        let mut broken = hello();
        broken[5] ^= 1;
        let long = [hello().as_slice(), &[0; 100]].concat();
        for datagram in [b"".as_slice(), b"x", &broken, &long, &[0xff; 1400]] {
            pc.send_udp(&udp, datagram).await;
            assert!(!answered(&udp).await);
            assert_eq!(pc.medium(), None);
        }
        pc.send_udp(&udp, &hello()).await;
        assert!(answered(&udp).await);
        assert_eq!(pc.medium(), Some(Medium::Udp));
        let answer = pc.ask(&pc.upgrade("")).await;
        assert!(answer.starts_with("HTTP/1.1 503 "), "{answer}");
    });
}

#[test]
fn a_udp_client_takes_over_from_another_port_with_a_hello() {
    with_address(async |pc| {
        let (old, new) = (pc.udp(5000), pc.udp(5001));
        pc.send_udp(&old, &hello()).await;
        assert!(answered(&old).await);
        pc.send_udp(&new, b"not a hello").await;
        assert!(!answered(&new).await);
        pc.send_udp(&old, &hello()).await;
        assert!(answered(&old).await, "the first client is still served");
        pc.send_udp(&new, &hello()).await;
        assert!(answered(&new).await);
        assert!(!answered(&old).await);
    });
}

#[test]
fn other_addresses_are_not_heard() {
    // a computer that bridges its networks: frames of another sender reach the device
    plugged_in(
        |_| static_config([10, 9, 9, 9], 8),
        async |pc| {
            let udp = pc.udp(5000);
            pc.send_udp(&udp, &hello()).await;
            assert!(!answered(&udp).await);
            assert_eq!(pc.medium(), None);
            let mut socket = TcpSocket::new(pc.stack, leak([0; 512]), leak([0; 512]));
            let connect = socket.connect((pc.device(), HTTP_PORT));
            assert!(with_timeout(SILENCE, connect).await.is_err());
        },
    );
}

#[test]
fn a_client_that_takes_nothing_is_dropped() {
    with_address(async |pc| {
        let mut stuck = pc.websocket().await;
        let request = frame(9, &[7; 100]);
        // the echoes fill the buffers of both ends until the device gives up
        while let Ok(Ok(_)) = with_timeout(SILENCE * 4, stuck.write(&request)).await {}
        while pc.medium().is_some() {
            Timer::after_millis(1).await;
        }
        let mut next = pc.websocket().await;
        echoes(&mut next, b"next").await;
    });
}

/// The page is there while the API is in use.
#[test]
fn the_page_loads_beside_the_api() {
    assert_eq!(HTTP_SOCKETS, 2);
    with_address(async |pc| {
        let mut api = pc.websocket().await;
        let page = pc
            .ask("GET / HTTP/1.1\r\nHost: localhost:8080\r\n\r\n")
            .await;
        assert!(page.ends_with("</html>\n"));
        echoes(&mut api, b"abc").await;
    });
}
