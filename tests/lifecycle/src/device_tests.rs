//! A device with its armed levels shown and its choices stored, through the real client.

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lifecycle_api::Voltage;
use tests_common::{ARM_PLACES, Fate, TestDevice, TestProcessEventsAsync};
use tokio::time::sleep;
use wire_weaver::lifecycle::{Gate, Instant, Level, Levels};
use wire_weaver::prelude::*;
use wire_weaver::shrink_wrap::{Error as ShrinkWrapError, UNib32};
use wire_weaver_client::observe::{Observed, on_change};
use wire_weaver_client::{Armed, ArmingLoss, CallError, ClientConfig, Commander, Error, WwClient};
use ww_arming::{End, Ended};
use ww_client_server::ResourceIndex;
use ww_device::arming::Arms;
use ww_error::CommonError;
use ww_lifecycle::{
    ChoiceError, Event, HoldTime, LastAction, LastActionOwned, LevelChoices, LevelChoicesOwned,
    OpenHold, OpenHoldOwned, Outcome, PathId, StoreState, WithoutHost,
};
use ww_lifecycle_device::ArmedLevels;
use ww_settings::fake_flash::FakeFlash;
use ww_settings::{Key, Store};
use ww_si::Millis;

use crate::stored_tests::chosen_with_holds;

pub const MS: Duration = Duration::from_millis(1);

pub type Flash = FakeFlash<8, 2048>;
pub const FLASH_BASE: u32 = 0x0800_0000;
pub const CHOICES: Key = Key(2);

pub fn new_flash() -> Flash {
    Flash::new(FLASH_BASE, 2)
}

pub fn store_of(flash: Flash) -> Store<Flash, 256> {
    Store::new(flash, FLASH_BASE..FLASH_BASE + 2 * 2048).unwrap()
}

/// What the device does with its outputs, and its flash after each request.
#[derive(Default)]
pub struct Seen {
    pub writes: Vec<String>,
    pub flash: Option<Flash>,
}

struct Server {
    arms: &'static Arms<ARM_PLACES>,
    held: ArmedLevels<ARM_PLACES>,
    store: Store<Flash, 256>,
    observe: api_impl::ObserveState,
    now_ms: u64,
    seen: Arc<Mutex<Seen>>,
}

#[expect(
    clippy::unused_self,
    reason = "the generated dispatch calls every handler as a method"
)]
#[expect(
    clippy::unused_async,
    clippy::unused_async_trait_impl,
    reason = "the generated dispatch awaits every handler"
)]
impl Server {
    async fn new(flash: Flash, seen: Arc<Mutex<Seen>>) -> Self {
        let arms: &'static Arms<_> = Box::leak(Box::new(Arms::new(&api_impl::ARMING)));
        let mut server = Self {
            arms,
            held: ArmedLevels::new(arms, CHOICES),
            store: store_of(flash),
            observe: api_impl::ObserveState::new(Default::default()),
            now_ms: 0,
            seen,
        };
        // --8<-- [start:load]
        let levels = server.levels();
        _ = server.held.load(levels, &mut server.store).await;
        // --8<-- [end:load]
        server
    }

    fn note(&self, write: String) {
        self.seen.lock().unwrap().writes.push(write);
    }

    fn lifecycle_gate(&self) -> &Gate {
        self.arms.gate()
    }

    fn arming(&self) -> &Arms<ARM_PLACES> {
        self.arms
    }

    fn observe_state(&mut self) -> &mut api_impl::ObserveState {
        &mut self.observe
    }

    fn valid_indices_root_supply(&mut self) -> ValidIndices<'_> {
        ValidIndices::range_u32(0..2)
    }

    // --8<-- [start:handlers]
    async fn get_lifecycle_last_action(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
    ) -> GetResult<LastAction<'_>, CommonError<'_>> {
        self.held.last_action(Instant::from_millis(self.now_ms))
    }

    async fn get_lifecycle_open_holds(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
    ) -> GetResult<RefVec<'_, OpenHold<'_>>, CommonError<'_>> {
        self.held.open_holds(Instant::from_millis(self.now_ms))
    }

    async fn get_lifecycle_levels(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
    ) -> GetResult<LevelChoices<'_>, CommonError<'_>> {
        self.held.levels()
    }
    // --8<-- [end:handlers]

    async fn lifecycle_set_level(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        level: RefVec<'_, PathId>,
        time: Option<HoldTime>,
        without_host: WithoutHost,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, ChoiceError>>> {
        let set = self
            .held
            .set_level(&mut self.store, &level, time, without_host);
        let set = set.await;
        self.seen.lock().unwrap().flash = Some(self.store.flash().clone());
        RpcResult::Ready(set)
    }

    async fn lifecycle_reset_levels(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
    ) -> RpcResult<Result<(), CommonError<'_>>> {
        RpcResult::Ready(self.held.reset_levels(&mut self.store).await)
    }

    choice_handlers!();

    async fn set_supply_voltage(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        index_chain: [ResourceIndex; 1],
        value: Voltage,
    ) -> SetResult<CommonError<'_>> {
        let index = index_chain[0].get().0;
        self.note(format!("supply[{index}]={}", value.get()));
        Set
    }

    async fn get_supply_voltage(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        _index_chain: [ResourceIndex; 1],
    ) -> GetResult<Voltage, CommonError<'_>> {
        Value(Voltage::bounded(0))
    }

    async fn set_motor_enabled(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        value: bool,
    ) -> SetResult<CommonError<'_>> {
        self.note(format!("motor={value}"));
        Set
    }

    async fn get_motor_enabled(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
    ) -> GetResult<bool, CommonError<'_>> {
        Value(false)
    }
}

/// The levels of the bench.
pub fn levels() -> &'static [Level] {
    embassy_futures::block_on(Server::new(new_flash(), Arc::default())).levels()
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "the generated dispatch is async on every level"
)]
mod api_impl {
    wire_weaver::ww_codegen!(
        lifecycle_api :: Bench for super::Server,
        server = true, no_alloc = true, use_async = true,
        method_model = "_=immediate",
        property_model = "_=get_set",
        hold_elements = 2,
    );
}

impl TestProcessEventsAsync for Server {
    type Medium = ();

    async fn process_request_from<'a>(
        &mut self,
        origin: &wire_weaver::CallContext,
        bytes: &[u8],
        scratch: &'a mut [u8],
        out: &mut impl EventOut,
        medium: (),
    ) -> Result<&'a [u8], ShrinkWrapError> {
        self.process_request_from(origin, bytes, scratch, out, medium)
            .await
    }

    async fn poll(&mut self, out: &mut impl EventOut, now_ms: u64) {
        self.now_ms = now_ms;
        // --8<-- [start:poll]
        let changed = self.held.poll();
        if changed.last_action {
            self.mark_changed_lifecycle_last_action();
        }
        if changed.open_holds {
            self.mark_changed_lifecycle_open_holds();
        }
        if changed.levels {
            self.mark_changed_lifecycle_levels();
        }
        // --8<-- [end:poll]
        let mut buf = [0; 256];
        _ = self.poll_properties(out, (), now_ms * 1000, &mut buf).await;
    }

    fn arms(&self) -> Option<&'static Arms<ARM_PLACES>> {
        Some(self.arms)
    }

    fn levels(&mut self) -> Option<&mut dyn Levels> {
        Some(self)
    }
}

struct Client {
    cmd: Commander,
}

impl WwClient for Client {
    fn default_config() -> ClientConfig {
        ClientConfig::default()
    }

    fn try_from_cmd(cmd: Commander) -> Result<Self, Error> {
        Ok(Self { cmd })
    }
}

mod api_client {
    wire_weaver::ww_codegen!(
        lifecycle_api :: Bench for super::Client,
        client = "std_client",
    );
}

/// A bench with its client.
struct Bench {
    client: Client,
    seen: Arc<Mutex<Seen>>,
    _device: TestDevice,
}

/// Places of the levels' ids on their paths from the root.
pub const SUPPLY_0: &[u32] = &[1, 0];
pub const SUPPLY_1: &[u32] = &[1, 1];
pub const MOTOR: &[u32] = &[2];

pub fn path(ids: &[u32]) -> Vec<PathId> {
    ids.iter().map(|id| PathId::new(UNib32(*id))).collect()
}

pub fn ms(ms: u32) -> HoldTime {
    HoldTime::new(UNib32(ms))
}

impl Bench {
    async fn start(name: &str, flash: Flash) -> Self {
        let seen = Arc::<Mutex<Seen>>::default();
        let device = tests_common::start_device_async_udp(
            name,
            Server::new(flash, seen.clone()).await,
            lifecycle_api::BENCH_FULL_GID,
            lifecycle_api::BENCH_WIRE_VERSION,
            tests_common::api!(api_impl),
            Box::new(|_| Fate::Deliver),
        );
        let config = |_| {
            ClientConfig::new()
                .in_process_path(device.path())
                .resolver(tests_common::resolver())
        };
        let client = Client::config(config).connect().await.expect("connect");
        Self {
            client,
            seen,
            _device: device,
        }
    }

    async fn last_action(&self) -> LastActionOwned {
        let read = self.client.lifecycle().read_last_action();
        read.read().await.unwrap()
    }

    async fn open_holds(&self) -> Vec<OpenHoldOwned> {
        let read = self.client.lifecycle().read_open_holds();
        read.read().await.unwrap()
    }

    async fn levels(&self) -> LevelChoicesOwned {
        self.client.lifecycle().read_levels().read().await.unwrap()
    }

    async fn choose(
        &self,
        level: &[u32],
        time: Option<HoldTime>,
        without_host: WithoutHost,
    ) -> Result<(), CallError<ChoiceError>> {
        let lifecycle = self.client.lifecycle();
        lifecycle
            .set_level(path(level), time, without_host)
            .call()
            .await
    }

    async fn arm_motor(&self) -> Armed {
        self.client.motor().arm("ramp test").send().await.unwrap()
    }

    /// The motor's last action, once the device is through with it.
    async fn motor_ended(&self) -> (Event, Outcome) {
        loop {
            let (event, level, who, outcome) = action(self.last_action().await);
            assert_eq!((level, who.as_str()), (path(MOTOR), "ramp test"));
            if outcome != Outcome::Acting {
                return (event, outcome);
            }
        }
    }

    fn writes(&self) -> Vec<String> {
        std::mem::take(&mut self.seen.lock().unwrap().writes)
    }
}

const NOBODY: [OpenHoldOwned; 0] = [];

#[track_caller]
pub fn action(last: LastActionOwned) -> (Event, Vec<PathId>, String, Outcome) {
    match last {
        LastActionOwned::Action {
            event,
            level,
            who,
            outcome,
            ..
        } => (event, level, who, outcome),
        other => panic!("no action: {other:?}"),
    }
}

#[track_caller]
pub fn value<T: std::fmt::Debug, E: std::fmt::Debug>(event: Result<Observed<T>, E>) -> T {
    match event {
        Ok(update) => update.value,
        Err(e) => panic!("an update, got {e:?}"),
    }
}

/// Runs a test on a `LocalSet`, where the device's task is.
pub fn local(test: impl Future<Output = ()> + 'static) -> Pin<Box<dyn Future<Output = ()>>> {
    Box::pin(async { tokio::task::LocalSet::new().run_until(test).await })
}

#[tokio::test(start_paused = true)]
async fn every_client_sees_what_happened_last_and_who_has_what() {
    local(async {
        let bench = Bench::start("std_lifecycle/shown", new_flash()).await;
        assert_eq!(
            bench.last_action().await,
            LastActionOwned::NothingSinceStart
        );
        assert_eq!(bench.open_holds().await, NOBODY);

        let supply = bench.client.supply(1).arm("bench").auto_ping();
        let supply = supply.send().await.unwrap();
        // pinged several times: the age is that of the arming, not of the last ping
        sleep(3000 * MS).await;
        let motor = bench.arm_motor().await;
        let open = bench.open_holds().await;
        let shown: Vec<_> = open
            .iter()
            .map(|open| (open.level.clone(), open.who.as_str(), open.time))
            .collect();
        let expected = [
            (path(SUPPLY_1), "bench", ms(2000)),
            (path(MOTOR), "ramp test", ms(500)),
        ];
        assert_eq!(shown, expected);
        let ages = open.iter().map(|open| open.ago.expect("known").get().0);
        let ages: Vec<_> = ages.collect();
        assert!((2950..=3050).contains(&ages[0]), "{ages:?}");
        assert!(ages[1] <= 50, "{ages:?}");

        // nobody pings the motor
        sleep(600 * MS).await;
        let last = bench.last_action().await;
        let LastActionOwned::Action { ago, failed, .. } = &last else {
            panic!("no action");
        };
        assert!((50..=150).contains(&ago.get().0), "{ago:?}");
        assert_eq!(failed.get().0, 0);
        let over = (
            Event::TimeOver,
            path(MOTOR),
            "ramp test".into(),
            Outcome::Done,
        );
        assert_eq!(action(last), over);
        assert_eq!(bench.writes(), ["motor=false"]);
        let open = bench.open_holds().await;
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].level, path(SUPPLY_1));
        drop(motor);

        supply.disarm(End::Closed).send().await.unwrap();
        sleep(50 * MS).await;
        let closed = (Event::Closed, path(SUPPLY_1), "bench".into(), Outcome::Done);
        assert_eq!(action(bench.last_action().await), closed);
        assert_eq!(bench.open_holds().await, NOBODY);
    })
    .await;
}

/// The three reasons of a loss, and the end in order beside them.
#[tokio::test(start_paused = true)]
async fn an_arming_that_ends_says_why() {
    local(async {
        let bench = Bench::start("std_lifecycle/why", new_flash()).await;
        let silent = bench.arm_motor().await;
        sleep(600 * MS).await;
        let ended = bench.motor_ended().await;
        assert_eq!(ended, (Event::TimeOver, Outcome::Done));

        let stopped = bench.arm_motor().await;
        stopped.disarm(End::Stopped).send().await.unwrap();
        let ended = bench.motor_ended().await;
        assert_eq!(ended, (Event::Stopped, Outcome::Done));

        let closed = bench.arm_motor().await;
        closed.disarm(End::Closed).send().await.unwrap();
        let ended = bench.motor_ended().await;
        assert_eq!(ended, (Event::Closed, Outcome::Done));

        // a handle that is dropped says that its program is gone, long before the time is over
        drop(bench.arm_motor().await);
        sleep(100 * MS).await;
        let ended = bench.motor_ended().await;
        assert_eq!(ended, (Event::Lost, Outcome::Done));
        assert_eq!(bench.writes(), ["motor=false"; 4]);
        drop(silent);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn an_observer_hears_of_armings_and_actions_and_of_no_ping() {
    local(async {
        let bench = Bench::start("std_lifecycle/observed", new_flash()).await;
        let lifecycle = bench.client.lifecycle();
        let open = lifecycle.observe_open_holds(on_change(MS));
        let mut open = open.subscribe().await.unwrap();
        let last = lifecycle.observe_last_action(on_change(MS));
        let mut last = last.subscribe().await.unwrap();

        // the values to start from: the second subscription at a level sends those of the first again
        sleep(50 * MS).await;
        while let Some(start) = open.try_recv().unwrap() {
            assert_eq!(start.value, NOBODY);
        }
        while let Some(start) = last.try_recv().unwrap() {
            assert_eq!(start.value, LastActionOwned::NothingSinceStart);
        }

        let supply = bench.client.supply(0).arm("bench").auto_ping();
        let supply = supply.send().await.unwrap();
        let held = value(open.recv().await);
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].who, "bench");
        // pinged twenty times
        sleep(10_000 * MS).await;
        assert!(open.try_recv().unwrap().is_none(), "no traffic for a ping");
        assert!(last.try_recv().unwrap().is_none(), "nothing ended");

        supply.disarm(End::Closed).send().await.unwrap();
        assert_eq!(value(open.recv().await), NOBODY);
        let closed = (Event::Closed, path(SUPPLY_0), "bench".into(), Outcome::Done);
        let mut told = action(value(last.recv().await));
        if told.3 == Outcome::Acting {
            told = action(value(last.recv().await));
        }
        assert_eq!(told, closed);
        sleep(100 * MS).await;
        assert!(open.try_recv().unwrap().is_none(), "once for an end");

        // another program takes it: the last action is the same
        let again = bench.client.supply(0).arm("other").auto_ping();
        let _again = again.send().await.unwrap();
        assert_eq!(value(open.recv().await)[0].who, "other");
        sleep(100 * MS).await;
        assert!(last.try_recv().unwrap().is_none(), "nothing ended");
    })
    .await;
}

/// The choices are stored by the names of the levels, so a device that had holds before keeps them.
#[tokio::test(start_paused = true)]
async fn choices_stored_by_a_device_with_holds_count() {
    let flash = chosen_with_holds();
    local(async {
        let bench = Bench::start("std_lifecycle/moved", flash).await;
        let levels = bench.levels().await;
        assert_eq!(levels.stored, StoreState::Loaded);
        let levels: Vec<_> = levels
            .levels
            .into_iter()
            .map(|level| (level.level, level.time, level.without_host))
            .collect();
        let expected = [
            (path(SUPPLY_0), None, WithoutHost::KeepGoing),
            (path(SUPPLY_1), Some(ms(4000)), WithoutHost::Stop),
            (path(MOTOR), Some(ms(300)), WithoutHost::Stop),
        ];
        assert_eq!(levels, expected);
        let supply = bench.client.supply(0).arm("bench").send().await.unwrap();
        assert!(supply.keeps_going());
        assert_eq!(supply.time(), Millis::new(2000));
        let supply = bench.client.supply(1).arm("bench").send().await.unwrap();
        assert!(!supply.keeps_going());
        assert_eq!(supply.time(), Millis::new(4000));
        assert_eq!(bench.arm_motor().await.time(), Millis::new(300));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_choice_counts_and_outlives_a_restart() {
    local(async {
        let bench = Bench::start("std_lifecycle/choice", new_flash()).await;
        let levels = bench.levels().await;
        assert_eq!(levels.stored, StoreState::Loaded);
        let paths: Vec<_> = levels.levels.iter().map(|l| l.level.clone()).collect();
        assert_eq!(paths, [path(SUPPLY_0), path(SUPPLY_1), path(MOTOR)]);
        assert!(levels.levels.iter().all(|l| l.time.is_none()));

        let chosen = bench.choose(SUPPLY_1, Some(ms(3000)), WithoutHost::KeepGoing);
        chosen.await.unwrap();
        let flash = bench.seen.lock().unwrap().flash.clone().unwrap();

        // another device with this flash, as after a restart: the choice is there before the first arming
        let bench = Bench::start("std_lifecycle/choice_after", flash).await;
        let mut levels = bench.levels().await.levels;
        assert_eq!(levels[0].without_host, WithoutHost::Stop);
        let level = levels.swap_remove(1);
        assert_eq!(level.time_min, Some(ms(10)));
        assert_eq!((level.time_default, level.time_max), (ms(2000), ms(5000)));
        assert_eq!(level.time, Some(ms(3000)));
        assert_eq!(level.without_host, WithoutHost::KeepGoing);
        let armed = bench.client.supply(1).arm("bench").send().await.unwrap();
        assert!(armed.keeps_going());
        assert_eq!(bench.open_holds().await[0].time, ms(3000));
        sleep(3100 * MS).await;
        // the program hears that its time was over, and that the outputs stayed
        let Error::ArmingLost(lost) = armed.alive().await.unwrap_err() else {
            panic!("still armed");
        };
        let ArmingLoss::Ended(end) = lost.why() else {
            panic!("{lost:?}");
        };
        assert_eq!((end.why, end.kept), (Ended::TimeOver, true));
        assert!(bench.writes().is_empty(), "the output stays");
        let kept = (
            Event::TimeOver,
            path(SUPPLY_1),
            "bench".into(),
            Outcome::Kept,
        );
        assert_eq!(action(bench.last_action().await), kept);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn keep_going_counts_for_an_open_arming_and_a_time_for_the_next_one() {
    local(async {
        let bench = Bench::start("std_lifecycle/when", new_flash()).await;
        let armed = bench.client.supply(0).arm("bench").send().await.unwrap();
        let lifecycle = bench.client.lifecycle();
        let both = lifecycle.set_level(path(SUPPLY_0), Some(ms(500)), WithoutHost::KeepGoing);
        both.call().await.unwrap();
        assert_eq!(bench.open_holds().await[0].time, ms(2000), "as granted");
        // over the chosen time, under the granted one
        sleep(1500 * MS).await;
        assert_eq!(
            bench.last_action().await,
            LastActionOwned::NothingSinceStart
        );
        sleep(700 * MS).await;
        let (event, _, _, outcome) = action(bench.last_action().await);
        assert_eq!((event, outcome), (Event::TimeOver, Outcome::Kept));
        assert!(bench.writes().is_empty(), "the output stays");
        drop(armed);

        let armed = bench.client.supply(0).arm("bench").send().await.unwrap();
        assert_eq!(armed.time(), Millis::new(500));
        // back to a stop, for this arming too
        let stop = lifecycle.stop_without_host(path(SUPPLY_0));
        stop.call().await.unwrap();
        sleep(700 * MS).await;
        let (event, _, _, outcome) = action(bench.last_action().await);
        assert_eq!((event, outcome), (Event::TimeOver, Outcome::Done));
        assert_eq!(bench.writes(), ["supply[0]=0"]);

        lifecycle.reset_levels().call().await.unwrap();
        let levels = bench.levels().await.levels;
        assert!(levels.iter().all(|level| level.time.is_none()));
    })
    .await;
}

#[track_caller]
pub fn refused(result: Result<(), CallError<ChoiceError>>) -> ChoiceError {
    match result {
        Err(CallError::Device(e)) => e,
        other => panic!("{other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_choice_the_api_does_not_allow_is_refused() {
    local(async {
        let bench = Bench::start("std_lifecycle/refused", new_flash()).await;
        let keep_going = bench.choose(MOTOR, None, WithoutHost::KeepGoing).await;
        assert_eq!(refused(keep_going), ChoiceError::KeepGoingNotAllowed);
        for time in [0, 9, 1001, u32::MAX] {
            let time = bench.choose(MOTOR, Some(ms(time)), WithoutHost::Stop).await;
            let range = ChoiceError::TimeOutOfRange {
                min: ms(10),
                max: ms(1000),
            };
            assert_eq!(refused(time), range);
        }
        // the trait of a level is not a level
        for level in [&[][..], &[0], &[1], &[1, 2], &[2, 0], &[2, 1], &[9]] {
            let none = bench.choose(level, None, WithoutHost::Stop).await;
            assert_eq!(refused(none), ChoiceError::NoSuchLevel, "{level:?}");
        }
        let levels = bench.levels().await.levels;
        assert!(levels.iter().all(|l| l.time.is_none()));
        assert!(levels.iter().all(|l| l.without_host == WithoutHost::Stop));
        assert!(!bench.arm_motor().await.keeps_going());
    })
    .await;
}

/// Each part of a choice has a call of its own, which leaves the other part as it was.
#[tokio::test(start_paused = true)]
async fn a_time_and_what_happens_without_a_host_are_chosen_apart() {
    local(async {
        let bench = Bench::start("std_lifecycle/apart", new_flash()).await;
        let lifecycle = bench.client.lifecycle();
        let supply = async || {
            let level = bench.levels().await.levels.swap_remove(0);
            (level.time, level.without_host)
        };
        assert_eq!(bench.levels().await.levels[0].time_min, Some(ms(10)));
        let at = || path(SUPPLY_0);
        lifecycle
            .keep_going_without_host(at())
            .call()
            .await
            .unwrap();
        assert_eq!(supply().await, (None, WithoutHost::KeepGoing));
        lifecycle
            .set_time(at(), Some(ms(700)))
            .call()
            .await
            .unwrap();
        assert_eq!(supply().await, (Some(ms(700)), WithoutHost::KeepGoing));
        lifecycle.stop_without_host(at()).call().await.unwrap();
        assert_eq!(supply().await, (Some(ms(700)), WithoutHost::Stop));
        lifecycle.set_time(at(), None).call().await.unwrap();
        assert_eq!(supply().await, (None, WithoutHost::Stop));

        // both parts at once, as before
        let both = bench.choose(SUPPLY_0, Some(ms(300)), WithoutHost::KeepGoing);
        both.await.unwrap();
        assert_eq!(supply().await, (Some(ms(300)), WithoutHost::KeepGoing));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_part_of_a_choice_the_api_does_not_allow_is_refused() {
    local(async {
        let bench = Bench::start("std_lifecycle/part_refused", new_flash()).await;
        let lifecycle = bench.client.lifecycle();
        let keep_going = lifecycle.keep_going_without_host(path(MOTOR)).call().await;
        assert_eq!(refused(keep_going), ChoiceError::KeepGoingNotAllowed);
        let time = lifecycle.set_time(path(MOTOR), Some(ms(9))).call().await;
        let range = ChoiceError::TimeOutOfRange {
            min: ms(10),
            max: ms(1000),
        };
        assert_eq!(refused(time), range);
        let nowhere = || path(&[9]);
        let time = lifecycle.set_time(nowhere(), None).call().await;
        assert_eq!(refused(time), ChoiceError::NoSuchLevel);
        let stop = lifecycle.stop_without_host(nowhere()).call().await;
        assert_eq!(refused(stop), ChoiceError::NoSuchLevel);
        let levels = bench.levels().await.levels;
        assert!(levels.iter().all(|l| l.time.is_none()));
        assert!(levels.iter().all(|l| l.without_host == WithoutHost::Stop));
    })
    .await;
}
