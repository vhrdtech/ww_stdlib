//! A device on a blocking server whose levels another board arms, on a clock set by hand.

use std::time::Duration;

use embassy_futures::block_on;
use tests_common::blocking_line::{Packets, Sim};
use wire_weaver::lifecycle::{ArmTable, Gate, GoingDown, HoldRule, Instant, Level, Levels};
use wire_weaver::prelude::*;
use wire_weaver::shrink_wrap::{Error as ShrinkWrapError, UNib32};
use wire_weaver::ww_version::FullVersion;
use wire_weaver::{BlockingEventQueue, CallContext, WireWeaverApiBackend};
use ww_client_server::ResourceIndex;
use ww_device::arming::{Arms, WithArms};
use ww_device::client::arming::Program;
use ww_device::client::blocking::{Buffers, Clock as _};
use ww_device::timed::NoTimed;
use ww_lifecycle::{
    ChoiceError, Event, HoldTime, LastAction, LevelChoices, OpenHold, Outcome, PathId, WithoutHost,
};
use ww_lifecycle_device::{ArmedLevels, ShownArms};
use ww_settings::Store;
use ww_si::Millis;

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

    fn get_lifecycle_levels(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
    ) -> GetResult<LevelChoices<'_>, CommonError<'_>> {
        self.held.levels()
    }

    fn lifecycle_set_level(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        level: RefVec<'_, PathId>,
        time: Option<HoldTime>,
        without_host: WithoutHost,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, ChoiceError>>> {
        let set = self
            .held
            .set_level(&mut self.store, &level, time, without_host);
        RpcResult::Ready(block_on(set))
    }

    fn lifecycle_reset_levels(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
    ) -> RpcResult<Result<(), CommonError<'_>>> {
        RpcResult::Ready(block_on(self.held.reset_levels(&mut self.store)))
    }

    fn lifecycle_set_time(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        level: RefVec<'_, PathId>,
        time: Option<HoldTime>,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, ChoiceError>>> {
        RpcResult::Ready(block_on(self.held.set_time(&mut self.store, &level, time)))
    }

    fn lifecycle_stop_without_host(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        level: RefVec<'_, PathId>,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, ChoiceError>>> {
        RpcResult::Ready(block_on(
            self.held.stop_without_host(&mut self.store, &level),
        ))
    }

    fn lifecycle_keep_going_without_host(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        level: RefVec<'_, PathId>,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, ChoiceError>>> {
        let set = self.held.keep_going_without_host(&mut self.store, &level);
        RpcResult::Ready(block_on(set))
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
        lifecycle_api :: Bench for super::Server,
        server = true, no_alloc = true, use_async = false,
        method_model = "_=immediate",
        property_model = "voltage=value_on_changed, enabled=value_on_changed, _=get_set",
        introspect = "no_docs",
        hold_elements = 2,
        omit = ["supply.arming.state", "motor.arming.state"],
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
        lifecycle_api::BENCH_FULL_GID
    }

    fn levels(&mut self) -> Option<&mut dyn Levels> {
        Some(self)
    }
}

mod remote {
    wire_weaver::ww_codegen!(
        lifecycle_api :: Bench for Remote,
        client = "embedded", use_async = false, slot_len = 512,
    );
}

fn token() -> u64 {
    0x1234_5678_9abc_def0
}

fn path(ids: [u32; 2]) -> [PathId; 2] {
    ids.map(|id| PathId::new(UNib32(id)))
}

/// `shown` has the token in no way that a number is printed.
#[track_caller]
fn assert_no_token(shown: &impl std::fmt::Debug) {
    let shown = format!("{shown:?} {shown:x?}");
    for token in [format!("{}", token()), format!("{:x}", token())] {
        assert!(!shown.contains(&token), "{shown}");
    }
    assert!(!shown.contains("Token"), "{shown}");
}

fn leak<T>(value: T) -> &'static mut T {
    Box::leak(Box::new(value))
}

type World<const P: usize> = Sim<Packets, Server, WithArms<NoTimed, P>>;

/// A device that serves `backend`, with a table of `P` places.
fn world<const P: usize>(arms: &'static Arms<P>, backend: Server) -> World<P> {
    let config = ww_device::LinkConfig::new(
        lifecycle_api::BENCH_FULL_GID,
        lifecycle_api::BENCH_WIRE_VERSION,
        api_impl::api_hash(),
        api_impl::image_facts(),
        ww_client_server::COMPACT_VERSION,
    );
    World::with_arming(config, backend, arms)
}

#[track_caller]
fn got<T>(value: GetResult<T, CommonError<'_>>) -> T {
    match value {
        GetResult::Value(value) => value,
        _ => panic!("no room"),
    }
}

/// How long ago the one armed level was armed.
#[track_caller]
fn age(held: &mut ArmedLevels<PLACES>, now: Instant) -> u32 {
    let open = got(held.open_holds(now));
    assert_eq!(open.len(), 1);
    let open = open.iter().next().expect("one").expect("an armed level");
    open.ago.expect("the table knows it").get().0
}

#[test]
fn a_blocking_device_stores_and_shows_the_same() {
    let backend = Server::new();
    let supply = path([1, 1]);
    let supply = RefVec::Slice { slice: &supply };
    let time = Some(HoldTime::new(UNib32(300)));
    let world = world(backend.arms, backend);
    let mut buffers = Buffers::<{ remote::MESSAGE_LEN }>::new();
    let config = remote::link_config(token);
    let mut board = remote::Remote::connect(world.line(), world.clone(), config, &mut buffers)
        .expect("connect");
    let lifecycle = board.lifecycle();
    let chosen = lifecycle.set_level(supply, time, WithoutHost::KeepGoing);
    chosen.blocking_call().expect("stored");
    assert!(world.device().backend.held.poll().levels);

    let at = board.supply(1).arm_path();
    let me = Program::new(token(), "other board");
    let armed = board.link().arm(&me, &at, None);
    let _armed = armed.expect("armed");
    let taken = world.now();
    {
        let mut device = world.device();
        let changed = device.backend.held.poll();
        assert!(changed.open_holds);
        assert!(!changed.last_action, "nothing ended");
        let now = taken + Duration::from_millis(100);
        let at_first = age(&mut device.backend.held, taken);
        let open: Vec<_> = got(device.backend.held.open_holds(now))
            .iter()
            .map(|open| open.expect("an armed level"))
            .collect();
        assert_eq!(open.len(), 1);
        assert_eq!((open[0].level, open[0].who), (supply, "other board"));
        assert_eq!(open[0].time, HoldTime::new(UNib32(300)));
        assert_no_token(&open);
        assert_eq!(age(&mut device.backend.held, now), at_first + 100);
    }

    // nobody pings
    world.pass(Duration::from_millis(400));
    let now = world.now();
    {
        let mut device = world.device();
        assert!(device.backend.held.poll().last_action);
        assert_eq!(got(device.backend.held.open_holds(now)).len(), 0);
        device.backend.now = now;
    }
    // the other board reads it
    let last = board.lifecycle().read_last_action();
    let last = last.blocking_call().expect("read");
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
}

#[test]
fn a_device_that_goes_down_shows_it_as_its_last_action() {
    let backend = Server::new();
    // what a device without choices uses alone
    let mut shown = ShownArms::new(backend.arms);
    let world = world(backend.arms, backend);
    let mut buffers = Buffers::<{ remote::MESSAGE_LEN }>::new();
    let config = remote::link_config(token);
    let mut board = remote::Remote::connect(world.line(), world.clone(), config, &mut buffers)
        .expect("connect");
    let at = board.motor().arm_path();
    let me = Program::new(token(), "ramp test");
    let armed = board.link().arm(&me, &at, None);
    let _armed = armed.expect("armed");
    let now = world.now();
    let mut device = world.device();
    shown.set_levels(device.backend.levels());
    device.backend.motor_enabled = true;
    _ = (device.backend.held.poll(), shown.poll());

    device.go_down(GoingDown::Reboot);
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
        version: Some(ww_arming::ARMING_FULL_GID.version),
    };
    let arms: &'static Arms<1> = leak(Arms::new(&TABLE));
    let mut shown = ShownArms::new(arms);
    shown.set_levels(LEVELS);
    let world = world(arms, Server::new());
    let who = "sixteen letters!";
    assert_eq!(who.len(), ww_arming::NAME_LEN_MAX);
    let mut buffers = Buffers::<{ remote::MESSAGE_LEN }>::new();
    let config = remote::link_config(token);
    let mut board = remote::Remote::connect(world.line(), world.clone(), config, &mut buffers)
        .expect("connect");
    let mut at = [ResourceIndex::new(UNib32(u32::MAX)); 9];
    at[8] = ResourceIndex::new(UNib32(1));
    let armed = board.link().arm(&Program::new(token(), who), &at, None);
    let _armed = armed.expect("armed");

    // as long after it as an age can say
    let open = got(shown.open_holds(world.now() + Duration::from_millis(u32::MAX.into())));
    let open: Vec<_> = open.iter().map(|open| open.expect("it fits")).collect();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].who, who);
    assert_eq!(open[0].level.len(), 8);
    let longest = HoldTime::new(UNib32(u32::MAX));
    assert_eq!((open[0].time, open[0].ago), (longest, Some(longest)));
}
