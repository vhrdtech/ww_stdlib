//! A device on a blocking server: another board holds a level of it and changes what it does without a host.
//! Its table is a small one, without the holder's own values and without the detailed report.

use std::time::Duration;

use embassy_futures::block_on;
use tests_common::blocking_line::{Packets, Sim};
use wire_weaver::lifecycle::{Event as DeviceEvent, Gate, GoingDown, Instant, Levels};
use wire_weaver::prelude::*;
use wire_weaver::shrink_wrap::{Error as ShrinkWrapError, UNib32};
use wire_weaver::ww_version::FullVersion;
use wire_weaver::{BlockingEventQueue, CallContext, WireWeaverApiBackend};
use ww_client_server::ResourceIndex;
use ww_device::client::blocking::{Buffers, Clock as _};
use ww_device::client::hold::Holder;
use ww_device::lifecycle::{HoldTable, SERVERS_MAX, SmallHolds};
use ww_lifecycle::{
    ChoiceError, Event, HoldTime, LastAction, LevelChoices, OpenHold, Outcome, PathId, WithoutHost,
};
use ww_lifecycle_device::{HeldLevels, ShownHolds};
use ww_settings::Store;

use crate::device_tests::{CHOICES, Flash, new_flash, store_of};

struct Server {
    holds: &'static SmallHolds<{ api_impl::PLACES }>,
    held: HeldLevels<{ api_impl::PLACES }, 0, SERVERS_MAX, 0>,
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
    fn new(flash: Flash) -> Self {
        let holds: &'static SmallHolds<_> = Box::leak(Box::new(SmallHolds::new()));
        let mut server = Self {
            holds,
            held: HeldLevels::new(holds, CHOICES),
            store: store_of(flash),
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
        self.holds.gate()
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
        self.held.open_holds()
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

pub fn token() -> u64 {
    0x1234_5678_9abc_def0
}

pub fn path(ids: [u32; 2]) -> [PathId; 2] {
    ids.map(|id| PathId::new(UNib32(id)))
}

/// `shown` has the token in no way that a number is printed.
#[track_caller]
pub fn assert_no_token(shown: &impl std::fmt::Debug) {
    let shown = format!("{shown:?} {shown:x?}");
    for token in [format!("{}", token()), format!("{:x}", token())] {
        assert!(!shown.contains(&token), "{shown}");
    }
    assert!(!shown.contains("Token"), "{shown}");
}

#[test]
fn a_device_that_goes_down_shows_it_as_its_last_action() {
    let mut server = Server::new(new_flash());
    // what a device without choices uses alone
    let mut shown = ShownHolds::new(server.holds);
    shown.set_levels(server.levels());
    _ = (server.held.poll(), shown.poll());
    let levels = server.levels();
    let why = DeviceEvent::GoingDown(GoingDown::Reboot);
    server.holds.begin(why, server.now, levels);
    assert!(server.held.poll().last_action);
    assert!(shown.poll().last_action);
    let GetResult::<_, CommonError>::Value(alone) = shown.last_action(server.now) else {
        panic!("no room");
    };
    let last = server.held.last_action(server.now);
    assert!(matches!(&last, GetResult::<_, CommonError>::Value(last) if *last == alone));
    let GetResult::<_, CommonError>::Value(LastAction::Action {
        event, level, who, ..
    }) = last
    else {
        panic!("no action");
    };
    assert_eq!((event, who), (Event::GoingDown, ""));
    assert_eq!(level.iter().count(), 0, "the whole device");
}

#[test]
fn a_blocking_device_stores_and_shows_the_same() {
    let server = Server::new(new_flash());
    let holds = server.holds;
    let config = ww_device::LinkConfig::new(
        lifecycle_api::BENCH_FULL_GID,
        lifecycle_api::BENCH_WIRE_VERSION,
        api_impl::api_hash(),
        api_impl::image_facts(),
        ww_client_server::COMPACT_VERSION,
    );
    let world = Sim::<Packets, Server, _>::with_lifecycle(config, server, holds);
    let mut buffers = Buffers::<{ remote::MESSAGE_LEN }>::new();
    let config = remote::link_config(token);
    let mut board = remote::Remote::connect(world.line(), world.clone(), config, &mut buffers)
        .expect("connect");

    let supply = path([1, 1]);
    let supply = RefVec::Slice { slice: &supply };
    let time = Some(HoldTime::new(UNib32(300)));
    let lifecycle = board.lifecycle();
    let chosen = lifecycle.set_level(supply, time, WithoutHost::KeepGoing);
    chosen.blocking_call().expect("stored");

    let at = board.supply(1).hold_path();
    let hold = board
        .link()
        .take_hold(Holder::new(7, "other board"), at, None);
    // nobody feeds it
    let _hold = hold.expect("taken");
    {
        let mut device = world.device();
        let GetResult::<_, CommonError>::Value(open) = device.backend.held.open_holds() else {
            panic!("no room");
        };
        let open: Vec<_> = open.iter().map(|hold| hold.expect("a hold")).collect();
        let expected = OpenHold {
            level: supply,
            who: "other board",
            time: HoldTime::new(UNib32(300)),
            ago: None,
        };
        assert_eq!(open, [expected]);
        assert_no_token(&open);
    }

    world.pass(Duration::from_millis(400));
    world.device().backend.now = world.now();
    let last = board.lifecycle().read_last_action();
    let last = last.blocking_call().expect("read");
    let last_shown = format!("{last:?}");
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
    assert_no_token(&last_shown);
    assert_eq!((event, outcome), (Event::Lost, Outcome::Kept));
    assert_eq!((level, who), (supply, "other board"));
}
