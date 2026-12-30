//! A device on a blocking server whose levels programs arm: its loop runs here, on a clock set by hand.

use embassy_futures::block_on;
use wire_weaver::lifecycle::{ArmTable, Gate, GoingDown, HoldRule, Instant, Level, Levels};
use wire_weaver::prelude::*;
use wire_weaver::shrink_wrap::{Error as ShrinkWrapError, SerializeShrinkWrap, UNib32};
use wire_weaver::ww_version::FullVersion;
use wire_weaver::{BlockingEventQueue, CallContext, Priority, WireWeaverApiBackend};
use ww_arming::calls::{ARM, ArmArgs};
use ww_arming::{ArmId, Take};
use ww_client_server::ResourceIndex;
use ww_client_server::builder::{PlainKind, write_request};
use ww_device::arming::{Arms, WithArms};
use ww_device::blocking::{PacketSink, Server as LinkServer};
use ww_device::timed::NoTimed;
use ww_device::ww_link::{Hello, LinkSetup, Message, Role, UsbFraming};
use ww_lifecycle::{Event, HoldTime, LastAction, OpenHold, Outcome, WithoutHost};
use ww_lifecycle_device::{ArmedLevels, ShownArms};
use ww_settings::Store;
use ww_si::Millis;

use crate::blocking_tests::{assert_no_token, path, token};
use crate::device_tests::{CHOICES, Flash, new_flash, store_of};
use crate::stored_tests::level;

const PLACES: usize = api_impl::PLACES;

struct Server {
    arms: &'static Arms<PLACES>,
    held: ArmedLevels<PLACES>,
    store: Store<Flash, 256>,
    supply_voltage: [lifecycle_api::Voltage; 2],
    motor_enabled: bool,
    observe: api_impl::ObserveState,
    now: Instant,
}

#[expect(
    clippy::unused_self,
    reason = "the generated dispatch calls every handler as a method"
)]
impl Server {
    fn new() -> Self {
        let arms: &'static Arms<PLACES> = leak(Arms::new(&api_impl::ARMING));
        let mut server = Self {
            arms,
            held: ArmedLevels::new(arms, CHOICES),
            store: store_of(new_flash()),
            supply_voltage: [lifecycle_api::Voltage::bounded(0); 2],
            motor_enabled: false,
            observe: api_impl::ObserveState::new(Default::default()),
            now: Instant::from_millis(0),
        };
        let levels = server.levels();
        block_on(server.held.load(levels, &mut server.store)).expect("the flash works");
        server
    }

    fn lifecycle_gate(&self) -> &Gate {
        self.arms.gate()
    }

    fn observe_state(&mut self) -> &mut api_impl::ObserveState {
        &mut self.observe
    }

    fn valid_indices_root_supply(&mut self) -> ValidIndices<'_> {
        ValidIndices::range_u32(0..2)
    }

    fn get_lifecycle_last_action(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
    ) -> GetResult<LastAction<'_>, CommonError<'_>> {
        self.held.last_action(self.now)
    }

    fn get_lifecycle_open_holds(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
    ) -> GetResult<RefVec<'_, OpenHold<'_>>, CommonError<'_>> {
        self.held.open_holds(self.now)
    }

    fn changed_supply_voltage(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _index_chain: [ResourceIndex; 1],
    ) {
    }

    fn changed_motor_enabled(&mut self, _cx: &mut Context<'_, impl BlockingEventOut>) {}
}

mod api_impl {
    wire_weaver::ww_codegen!(
        lifecycle_api :: ArmedBench for super::Server,
        server = true, no_alloc = true, use_async = false,
        method_model = "_=immediate",
        property_model = "voltage=value_on_changed, enabled=value_on_changed, _=get_set",
        introspect = "no_docs",
        hold_elements = 2,
        omit = ["lifecycle.choices", "supply.arming.state", "motor.arming.state"],
    );
}

impl WireWeaverApiBackend for Server {
    type Medium = ();

    fn process_bytes<'a>(
        &mut self,
        origin: &CallContext,
        out: &mut BlockingEventQueue<'_>,
        medium: (),
        data: &[u8],
        scratch: &'a mut [u8],
    ) -> Result<&'a [u8], ShrinkWrapError> {
        self.process_request_from(origin, data, scratch, out, medium)
    }

    fn version(&self) -> FullVersion<'_> {
        lifecycle_api::ARMED_BENCH_FULL_GID
    }

    fn levels(&mut self) -> Option<&mut dyn Levels> {
        Some(self)
    }
}

fn leak<T>(value: T) -> &'static mut T {
    Box::leak(Box::new(value))
}

/// A medium that takes every packet at once. What the device answers is not looked at.
struct Sink;

impl PacketSink for Sink {
    type Error = ();
    type Framing = UsbFraming;

    fn write_packet(&mut self, _packet: &[u8]) -> Result<(), ()> {
        Ok(())
    }
}

/// The loop of a device with a table of `P` places and a host connected to it.
struct Device<const P: usize> {
    server: LinkServer<'static, Sink, (), WithArms<NoTimed, P>>,
    backend: Server,
}

impl<const P: usize> Device<P> {
    fn new(arms: &'static Arms<P>, backend: Server) -> Self {
        let mut config = ww_device::LinkConfig::new(
            lifecycle_api::ARMED_BENCH_FULL_GID,
            lifecycle_api::ARMED_BENCH_WIRE_VERSION,
            api_impl::api_hash(),
            api_impl::image_facts(),
            ww_client_server::COMPACT_VERSION,
        );
        // only the armed levels have a time that runs out here
        config.ping_interval = std::time::Duration::from_secs(1000);
        config.peer_timeout = std::time::Duration::from_secs(3000);
        let server = LinkServer::new(
            config,
            Sink,
            leak([0; 64]),
            leak([0; 576]),
            leak([0; 512]),
            leak([0; 512]),
        );
        let mut device = Device {
            server: server.with_arming(arms),
            backend,
        };
        let session = 0x5eed;
        device.server.on_transport_up(device.backend.now);
        let hello = Hello::new(Role::Host, ww_client_server::GENERATION, session);
        device.push(&Message::Hello(hello));
        device.push(&Message::LinkSetup(LinkSetup {
            host_user_version: lifecycle_api::ARMED_BENCH_FULL_GID,
            host_max_message_len: 512,
            token: session,
            client_meta: None,
            host_user_wire: Some(lifecycle_api::ARMED_BENCH_WIRE_VERSION),
            host_model_wire: None,
        }));
        assert!(device.server.is_up());
        device
    }

    fn push(&mut self, message: &Message<'_>) {
        let mut buf = [0; 512];
        let (kind, payload) = message.encode(&mut buf).unwrap();
        let now = self.backend.now;
        self.server
            .on_message(now, kind, payload, &mut self.backend);
    }

    /// Arms a level whose trait is at `trait_at`, for the time in force.
    fn arm(&mut self, trait_at: impl IntoIterator<Item = u32>, who: &str) {
        let (mut args, mut request) = ([0; 64], [0; 256]);
        let id = ArmId::from_random(token());
        let take = Take { time: None, who };
        let args = ArmArgs { id, take }.to_ww_bytes(&mut args).unwrap();
        let path = trait_at.into_iter().chain([ARM]);
        let path: Vec<_> = path.map(|id| ResourceIndex::new(UNib32(id))).collect();
        let kind = PlainKind::Call(args);
        let request = write_request(&mut request, 7, Priority::NORMAL, &path, kind).unwrap();
        self.push(&Message::Data {
            channel: 0,
            bytes: request,
        });
    }

    /// The loop comes round after `ms`, with nothing received.
    fn pass(&mut self, ms: u64) {
        let now = Instant::from_millis(self.backend.now.as_micros() / 1000 + ms);
        self.backend.now = now;
        while self.server.timed_timeout().is_some_and(|at| at <= now) {
            self.server.poll_timed(now, &mut self.backend);
        }
        self.server.poll(now);
    }
}

#[track_caller]
fn got<T>(value: GetResult<T, CommonError<'_>>) -> T {
    match value {
        GetResult::Value(value) => value,
        _ => panic!("no room"),
    }
}

#[test]
fn a_blocking_device_shows_who_armed_a_level_and_keeps_its_id() {
    let mut backend = Server::new();
    let supply = path([1, 1]);
    let supply = RefVec::Slice { slice: &supply };
    let time = Some(HoldTime::new(UNib32(300)));
    let (held, store) = (&mut backend.held, &mut backend.store);
    block_on(held.set_level(store, &supply, time, WithoutHost::KeepGoing)).expect("stored");
    let mut device = Device::new(backend.arms, backend);
    _ = device.backend.held.poll();

    device.arm([1, 1, 1], "other board");
    assert!(device.backend.held.poll().open_holds);
    device.pass(100);
    let now = device.backend.now;
    let open: Vec<_> = got(device.backend.held.open_holds(now))
        .iter()
        .map(|open| open.expect("an armed level"))
        .collect();
    let expected = OpenHold {
        level: supply,
        who: "other board",
        time: HoldTime::new(UNib32(300)),
        ago: Some(HoldTime::new(UNib32(100))),
    };
    assert_eq!(open, [expected]);
    assert_no_token(&open);

    // nobody pings
    device.pass(300);
    let now = device.backend.now;
    assert!(device.backend.held.poll().last_action);
    let last = got(device.backend.held.last_action(now));
    assert_no_token(&last);
    let LastAction::Action {
        event,
        level,
        who,
        outcome,
        ..
    } = last
    else {
        panic!("no action");
    };
    assert_eq!((event, outcome), (Event::TimeOver, Outcome::Kept));
    assert_eq!((level, who), (supply, "other board"));
    assert_eq!(got(device.backend.held.open_holds(now)).len(), 0);
}

#[test]
fn a_device_that_goes_down_shows_it_as_its_last_action() {
    let backend = Server::new();
    // what a device without choices uses alone
    let mut shown = ShownArms::new(backend.arms);
    let mut device = Device::new(backend.arms, backend);
    shown.set_levels(device.backend.levels());
    device.arm([2, 1], "ramp test");
    device.backend.motor_enabled = true;
    _ = (device.backend.held.poll(), shown.poll());

    let now = device.backend.now;
    device
        .server
        .on_going_down(GoingDown::Reboot, || now, &mut device.backend);
    assert!(!device.backend.motor_enabled, "its safe value");
    assert!(device.backend.held.poll().last_action);
    assert!(shown.poll().last_action);
    assert_eq!(got(shown.open_holds(now)).len(), 0);
    let alone = got(shown.last_action(now));
    let last = got(device.backend.held.last_action(now));
    assert_eq!(last, alone);
    let LastAction::Action {
        event,
        level,
        who,
        outcome,
        ..
    } = last
    else {
        panic!("no action");
    };
    assert_eq!((event, outcome), (Event::GoingDown, Outcome::Done));
    assert_eq!(who, "");
    assert_eq!(level.iter().count(), 0, "the whole device");
}

/// The longest path, name and numbers there are.
#[test]
fn the_longest_armed_level_fits() {
    const LONGEST: Millis<u32> = Millis::new(u32::MAX);
    const PATH: &[Option<u32>] = &[Some(u32::MAX); 8];
    const LEVELS: &[Level] = &[Level {
        hold: Some(HoldRule {
            required: false,
            keep_going: true,
            time: LONGEST,
            time_max: LONGEST,
        }),
        ..level(1, 1, PATH, 0)
    }];
    static TABLE: ArmTable = ArmTable {
        levels: LEVELS,
        items: &[Some(1)],
        version: ww_arming::ARMING_FULL_GID.version,
    };
    let arms: &'static Arms<1> = leak(Arms::new(&TABLE));
    let mut shown = ShownArms::new(arms);
    shown.set_levels(LEVELS);
    let mut device = Device::new(arms, Server::new());
    let who = "sixteen letters!";
    assert_eq!(who.len(), ww_arming::NAME_LEN_MAX);
    device.arm([u32::MAX; 8].into_iter().chain([1]), who);

    let open = got(shown.open_holds(Instant::from_millis(u32::MAX.into())));
    let open: Vec<_> = open.iter().map(|open| open.expect("it fits")).collect();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].who, who);
    assert_eq!(open[0].level.len(), 8);
    let longest = HoldTime::new(UNib32(u32::MAX));
    assert_eq!((open[0].time, open[0].ago), (longest, Some(longest)));
}
