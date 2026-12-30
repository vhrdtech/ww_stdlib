//! The servers against a computer's IP stack, over a cable of memory: DHCP, the page, who gets in, and which client
//! has the API.

use super::api::{
    self, ApiBuffers, ApiRx, ApiServer, ApiState, ApiTx, TransportBuffers, halves, ws_buffer_len,
};
use super::hub::Medium;
use super::{Buffers, HTTP_SOCKETS, Hub, Metadata, SOCKETS, dhcp, http, stack_config};
use crate::page::Page;
use crate::{Addresses, HTTP_PORT, UDP_PORT};
use core::future::{Future, ready};
use core::pin::pin;
use core::sync::atomic::{AtomicBool, Ordering};
use core::task::{Context, Waker};
use embassy_futures::block_on;
use embassy_futures::join::join;
use embassy_futures::select::{select, select4};
use embassy_net::tcp::TcpSocket;
use embassy_net::udp::{PacketMetadata, UdpSocket};
use embassy_net::{Config, Ipv4Address, Ipv4Cidr, Stack, StackResources, StaticConfigV4};
use embassy_net_driver::{Capabilities, Driver, HardwareAddress, LinkState, RxToken, TxToken};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use std::boxed::Box;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::format;
use std::rc::Rc;
use std::string::String;
use std::sync::Arc;
use std::task::Wake;
use std::vec;
use std::vec::Vec;
use wire_weaver::shrink_wrap::Error as ShrinkWrapError;
use wire_weaver::ww_version::{GlobalTypeId, Version};
use wire_weaver::{CallContext, CriticalSectionRawMutex, EventQueue, WireWeaverAsyncApiBackend};
use ww_device::transport::{RxFramer, TxFramer};
use ww_device::ww_link::hello::{Role, udp};
use ww_device::ww_link::{
    ApiHashPair, CompactVersion, DisconnectReason, Framing, FullVersion, Hello, Kind, LinkSetup,
    Message, UdpFraming, WireVersion,
};
use ww_device::{LinkConfig, MessageRx, MessageTx, Priority};

#[cfg(feature = "arming")]
mod arming;
#[cfg(any(feature = "arming", feature = "lifecycle"))]
mod bench;
#[cfg(feature = "lifecycle")]
mod lifecycle;

const UID: [u8; 12] = *b"unit under t";
const MESSAGE: usize = 512;
const WS: usize = ws_buffer_len(MESSAGE);
const VERSION: FullVersion<'static> = FullVersion::new("test_api", Version::new(0, 1, 0));
/// A client the API server hears nothing of is let go of after this.
const PEER_TIMEOUT: Duration = Duration::from_millis(800);
/// The setup token of the clients.
const TOKEN: u64 = 0x1234;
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

/// What the device does with its clients.
#[derive(Copy, Clone)]
enum Api {
    /// [`echo`]
    Echo,
    /// The API server, with an API that answers nothing.
    Server,
    /// The API server, with something that can be held or armed.
    #[cfg(any(feature = "arming", feature = "lifecycle"))]
    Bench(&'static bench::Bench),
}

struct Silent;

impl WireWeaverAsyncApiBackend for Silent {
    type Medium = ();
    type Lock = CriticalSectionRawMutex;

    fn process_bytes<'a>(
        &mut self,
        _origin: &CallContext,
        _out: &mut EventQueue<'_, Self::Lock>,
        _medium: (),
        _data: &[u8],
        _scratch: &'a mut [u8],
    ) -> impl Future<Output = Result<&'a [u8], ShrinkWrapError>> {
        ready(Ok(&[][..]))
    }

    fn version(&self) -> FullVersion<'_> {
        VERSION
    }
}

fn link_config() -> LinkConfig<'static> {
    let mut config = LinkConfig::new(
        VERSION,
        WireVersion::new(1, 0),
        ApiHashPair::empty(),
        Default::default(),
        CompactVersion::new(GlobalTypeId::new(513), 0, 2, 0),
    );
    config.peer_timeout = PEER_TIMEOUT.into();
    config
}

fn new_server(
    hub: &'static Hub,
    socket: UdpSocket<'static>,
    addresses: &Addresses,
    state: &'static mut ApiState,
) -> ApiServer<()> {
    let buffers = leak(ApiBuffers::<MESSAGE, WS>::new());
    api::server(link_config(), (), hub, socket, addresses, state, buffers)
}

/// Runs `test` on a computer that is set up by `config`, plugged into a device.
fn plugged_in(config: impl FnOnce(&Addresses) -> Config, test: impl AsyncFnOnce(Computer)) {
    plugged_into(Api::Echo, config, test);
}

fn plugged_into(
    api: Api,
    config: impl FnOnce(&Addresses) -> Config,
    test: impl AsyncFnOnce(Computer),
) {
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
    let state = leak(ApiState::new());
    let api = async {
        match api {
            Api::Echo => {
                let transport = leak(TransportBuffers::<MESSAGE, WS>::new());
                let patience = TEST_TIMEOUT;
                echo(halves(
                    hub,
                    sockets.api,
                    &addresses,
                    patience,
                    state,
                    transport,
                ))
                .await
            }
            Api::Server => {
                let mut server = new_server(hub, sockets.api, &addresses, state);
                loop {
                    let woke = server.wait().await;
                    server.handle(woke, &mut Silent).await;
                }
            }
            #[cfg(any(feature = "arming", feature = "lifecycle"))]
            Api::Bench(bench) => {
                let server = new_server(hub, sockets.api, &addresses, state);
                bench.serve(server).await
            }
        }
    };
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

/// [`with_address`], and the device has the API server.
fn with_server(test: impl AsyncFnOnce(Computer)) {
    plugged_into(
        Api::Server,
        |a| static_config(a.host, crate::PREFIX_LEN),
        test,
    );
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

    /// Waits until the client is let go of, and returns how long that took.
    async fn freed(&self) -> Duration {
        let start = Instant::now();
        while self.medium().is_some() {
            Timer::after_millis(1).await;
        }
        start.elapsed()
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

/// A client with a session, over either medium.
enum Session {
    Udp(UdpSocket<'static>, TxFramer<'static, UdpFraming>),
    WebSocket(TcpSocket<'static>),
}

impl Session {
    /// A client without a session yet: it sent its hello.
    async fn hello(pc: &Computer, medium: Medium, port: u16) -> Self {
        let mut client = match medium {
            Medium::Udp => Self::Udp(pc.udp(port), TxFramer::<UdpFraming>::new(leak([0; 1452]))),
            Medium::WebSocket => Self::WebSocket(pc.websocket().await),
        };
        client.say_hello(pc).await;
        client
    }

    async fn start(pc: &Computer, medium: Medium, port: u16) -> Self {
        let mut client = Self::hello(pc, medium, port).await;
        client.set_up(pc).await;
        assert_eq!(pc.medium(), Some(medium));
        client
    }

    async fn say_hello(&mut self, pc: &Computer) {
        let hello = Hello::new(Role::Host, ww_client_server::GENERATION, TOKEN);
        match self {
            Self::Udp(socket, framer) => {
                framer.new_session();
                pc.send_udp(socket, &udp::frame(&hello)).await;
            }
            Self::WebSocket(_) => self.send(pc, &Message::Hello(hello)).await,
        }
    }

    /// Link setup after the hello, up to the device's answer to it.
    async fn set_up(&mut self, pc: &Computer) {
        self.wait_for(Kind::DeviceInfo).await;
        let setup = LinkSetup {
            // a host without generated code, which every device takes
            host_user_version: FullVersion::new("", Version::new(0, 0, 0)),
            host_max_message_len: 500,
            token: TOKEN,
            client_meta: None,
            host_user_wire: None,
            host_model_wire: None,
        };
        self.send(pc, &Message::LinkSetup(setup)).await;
        self.wait_for(Kind::LinkReady).await;
    }

    async fn send(&mut self, pc: &Computer, message: &Message<'_>) {
        let mut scratch = [0; 120];
        let (kind, payload) = message.encode(&mut scratch).unwrap();
        self.send_bytes(pc, kind, payload).await;
    }

    async fn send_bytes(&mut self, pc: &Computer, kind: u8, payload: &[u8]) {
        match self {
            Self::Udp(socket, framer) => {
                assert!(framer.write(kind, payload).unwrap(), "the frame is empty");
                let len = framer.flush();
                pc.send_udp(socket, &framer.buf()[..len]).await;
            }
            Self::WebSocket(socket) => send(socket, &frame(kind, payload)).await,
        }
    }

    /// The payload of the next message of the kind `wanted`.
    async fn wait_for(&mut self, wanted: Kind) -> Vec<u8> {
        let mut buf = [0; 1500];
        let mut framer = RxFramer::<UdpFraming>::new(leak([0; 3000]));
        loop {
            match self {
                Self::Udp(socket, _) => {
                    let (len, _) = socket.recv_from(&mut buf).await.unwrap();
                    // the frozen hello is not the framer's
                    if UdpFraming::find_hello(&buf[..len]).is_some()
                        || framer.stage(&buf[..len]).is_err()
                    {
                        continue;
                    }
                    loop {
                        framer.reassemble();
                        match framer.message() {
                            Some((kind, payload)) if kind == wanted as u8 => {
                                return payload.to_vec();
                            }
                            Some(_) => {}
                            None => break,
                        }
                    }
                }
                Self::WebSocket(socket) => {
                    let mut head = [0; 2];
                    read_exact(socket, &mut head).await;
                    let len = match head[1] {
                        126 => {
                            read_exact(socket, &mut head).await;
                            usize::from(u16::from_be_bytes(head))
                        }
                        len => usize::from(len),
                    };
                    read_exact(socket, &mut buf[..len]).await;
                    if buf[0] == wanted as u8 {
                        return buf[1..len].to_vec();
                    }
                }
            }
        }
    }

    /// The computer ends the connection of a program that was killed. UDP has none.
    #[cfg(any(feature = "arming", feature = "lifecycle"))]
    fn reset(&mut self) {
        if let Self::WebSocket(socket) = self {
            socket.abort();
        }
    }

    async fn disconnect(&mut self, pc: &Computer) {
        let bye = Message::Disconnect {
            from: Role::Host,
            reason: DisconnectReason::RequestByUser,
        };
        self.send(pc, &bye).await;
    }
}

#[test]
fn a_client_that_disconnects_makes_room_at_once() {
    with_server(async |pc| {
        let media = [Medium::Udp, Medium::WebSocket, Medium::Udp, Medium::Udp];
        for (port, medium) in (5000..).zip(media) {
            let mut client = Session::start(&pc, medium, port).await;
            client.disconnect(&pc).await;
            let took = pc.freed().await;
            assert!(took < PEER_TIMEOUT / 2, "{medium:?}: {took:?}");
        }
        Session::start(&pc, Medium::WebSocket, 0).await;
    });
}

/// A program that was killed, or a computer that sleeps: no message, no close frame, no end of the connection.
#[test]
fn a_silent_client_makes_room_in_time() {
    with_server(async |pc| {
        let media = [Medium::Udp, Medium::WebSocket, Medium::Udp];
        for (port, medium) in (5000..).zip(media) {
            let silent = Session::start(&pc, medium, port).await;
            let took = pc.freed().await;
            assert!(took > PEER_TIMEOUT / 2, "{medium:?}: {took:?}");
            assert!(took < PEER_TIMEOUT * 2, "{medium:?}: {took:?}");
            drop(silent);
        }
        Session::start(&pc, Medium::WebSocket, 0).await;
    });
}

#[test]
fn a_client_without_a_session_does_not_keep_its_place() {
    with_server(async |pc| {
        for (port, medium) in (5000..).zip([Medium::Udp, Medium::WebSocket]) {
            let mut client = Session::hello(&pc, medium, port).await;
            while pc.medium().is_none() {
                Timer::after_millis(1).await;
            }
            // it goes on sending, but no link setup
            let start = Instant::now();
            while pc.medium().is_some() {
                client.send(&pc, &Message::Nop).await;
                Timer::after_millis(20).await;
            }
            assert!(start.elapsed() < PEER_TIMEOUT * 2, "{medium:?}");
        }
    });
}

#[test]
fn a_client_may_start_its_session_again() {
    with_server(async |pc| {
        for (port, medium) in (5000..).zip([Medium::Udp, Medium::WebSocket]) {
            let mut client = Session::start(&pc, medium, port).await;
            client.say_hello(&pc).await;
            client.set_up(&pc).await;
            assert_eq!(pc.medium(), Some(medium));
            client.disconnect(&pc).await;
            pc.freed().await;
        }
    });
}

#[test]
fn a_busy_place_is_kept() {
    with_server(async |pc| {
        for (port, medium) in (5000..).zip([Medium::Udp, Medium::WebSocket]) {
            let mut client = Session::start(&pc, medium, port).await;
            // the client's pings are all it takes
            for _ in 0..8 {
                Timer::after(PEER_TIMEOUT / 4).await;
                client.send(&pc, &Message::Ping).await;
                assert_eq!(pc.medium(), Some(medium));
            }
            let answer = pc.ask(&pc.upgrade("")).await;
            assert!(answer.starts_with("HTTP/1.1 503 "), "{medium:?}: {answer}");
            client.disconnect(&pc).await;
            pc.freed().await;
        }
    });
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

/// Notes that it was woken.
#[derive(Default)]
struct Woken(AtomicBool);

impl Wake for Woken {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[test]
fn waiting_for_a_client_leaves_the_stack_alone() {
    let addresses = Addresses::from_uid(&UID);
    let cable = Cable {
        rx: Frames::default(),
        tx: Frames::default(),
        mac: addresses.device_mac,
    };
    let resources = leak(StackResources::<SOCKETS>::new());
    let (device, mut runner) = embassy_net::new(cable, stack_config(&addresses), resources, 1);
    let buffers = leak(Buffers::<2920, 1024, 1452>::new());
    let sockets = buffers
        .sockets(leak(Metadata::new()), device, &addresses)
        .unwrap();
    let mut server = api::server(
        link_config(),
        (),
        leak(Hub::new()),
        sockets.api,
        &addresses,
        leak(ApiState::new()),
        leak(ApiBuffers::<MESSAGE, WS>::new()),
    );

    let stack_woken = Arc::new(Woken::default());
    let stack_waker = Waker::from(stack_woken.clone());
    let mut stack_task = pin!(runner.run());
    let server_waker = Waker::from(Arc::new(Woken::default()));
    // a new wait each time, as in a firmware's loop that something else woke
    let woken = [(); 3].map(|()| {
        stack_woken.0.store(false, Ordering::Relaxed);
        let mut cx = Context::from_waker(&stack_waker);
        assert!(stack_task.as_mut().poll(&mut cx).is_pending());
        let mut cx = Context::from_waker(&server_waker);
        assert!(pin!(server.wait()).poll(&mut cx).is_pending());
        stack_woken.0.load(Ordering::Relaxed)
    });
    assert_eq!(woken, [true, false, false], "the first registers its waker");
}
