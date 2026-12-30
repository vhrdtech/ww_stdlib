//! A device with its holds shown and its choices stored, through the real client.

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lifecycle_api::Voltage;
use tests_common::{Fate, TestDevice, TestProcessEventsAsync};
use tokio::time::sleep;
use wire_weaver::lifecycle::{Gate, Instant, Level, Levels};
use wire_weaver::prelude::*;
use wire_weaver::shrink_wrap::{Error as ShrinkWrapError, UNib32};
use wire_weaver_client::observe::{Observed, on_change};
use wire_weaver_client::{CallError, ClientConfig, Commander, Error, Hold, WwClient};
use ww_client_server::ResourceIndex;
use ww_client_server::hold::{HoldEnd, HoldEvent, HoldStateOwned};
use ww_device::lifecycle::{HoldTable, Holds};
use ww_error::CommonError;
use ww_lifecycle::{
    ChoiceError, Event, HoldTime, LastAction, LastActionOwned, LevelChoices, LevelChoicesOwned,
    OpenHold, OpenHoldOwned, Outcome, PathId, StoreState, WithoutHost,
};
use ww_lifecycle_device::HeldLevels;
use ww_settings::fake_flash::FakeFlash;
use ww_settings::{Key, Store};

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
    holds: &'static Holds<{ api_impl::PLACES }>,
    held: HeldLevels<{ api_impl::PLACES }>,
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
        let holds: &'static Holds<_> = Box::leak(Box::new(Holds::new()));
        let mut server = Self {
            holds,
            held: HeldLevels::new(holds, CHOICES),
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
        self.holds.gate()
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
        self.held.open_holds()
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
        self.note(format!(
            "supply[{}]={}",
            index_chain[0].get().0,
            value.get()
        ));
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

    fn holds(&self) -> Option<&'static dyn HoldTable> {
        Some(self.holds)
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

    async fn hold_supply(&self, index: u32, who: &str) -> Hold {
        let hold = self.client.supply(index).hold(who).auto_feed();
        hold.take().await.unwrap()
    }

    fn writes(&self) -> Vec<String> {
        std::mem::take(&mut self.seen.lock().unwrap().writes)
    }
}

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
async fn every_client_sees_what_happened_last_and_who_holds_what() {
    local(async {
        let bench = Bench::start("std_lifecycle/shown", new_flash()).await;
        assert_eq!(
            bench.last_action().await,
            LastActionOwned::NothingSinceStart
        );
        assert_eq!(
            bench.open_holds().await,
            [] as [ww_lifecycle::OpenHoldOwned; 0]
        );

        let supply = bench.hold_supply(1, "bench").await;
        let motor = bench.client.motor().hold("ramp test").take().await.unwrap();
        let open = bench.open_holds().await;
        let expected = [
            OpenHoldOwned {
                level: path(SUPPLY_1),
                who: "bench".into(),
                time: ms(2000),
                ago: None,
            },
            OpenHoldOwned {
                level: path(MOTOR),
                who: "ramp test".into(),
                time: ms(500),
                ago: None,
            },
        ];
        assert_eq!(open, expected);

        // nobody feeds the motor's hold
        sleep(600 * MS).await;
        let last = bench.last_action().await;
        let LastActionOwned::Action { ago, failed, .. } = &last else {
            panic!("no action");
        };
        assert!((50..=150).contains(&ago.get().0), "{ago:?}");
        assert_eq!(failed.get().0, 0);
        let lost = (Event::Lost, path(MOTOR), "ramp test".into(), Outcome::Done);
        assert_eq!(action(last), lost);
        assert_eq!(bench.writes(), ["motor=false"]);
        assert_eq!(bench.open_holds().await, expected[..1]);
        drop(motor);

        supply.end(HoldEnd::Closed).send().await.unwrap();
        let closed = (Event::Closed, path(SUPPLY_1), "bench".into(), Outcome::Done);
        assert_eq!(action(bench.last_action().await), closed);
        assert_eq!(
            bench.open_holds().await,
            [] as [ww_lifecycle::OpenHoldOwned; 0]
        );
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn an_observer_hears_of_holds_and_actions_and_of_no_sign_of_life() {
    local(async {
        let bench = Bench::start("std_lifecycle/observed", new_flash()).await;
        let lifecycle = bench.client.lifecycle();
        let mut open = lifecycle
            .observe_open_holds(on_change(MS))
            .subscribe()
            .await
            .unwrap();
        let mut last = lifecycle
            .observe_last_action(on_change(MS))
            .subscribe()
            .await
            .unwrap();
        // the values to start from: the second subscription at a level sends those of the first again
        sleep(50 * MS).await;
        while let Some(start) = open.try_recv().unwrap() {
            assert_eq!(start.value, [] as [ww_lifecycle::OpenHoldOwned; 0]);
        }
        while let Some(start) = last.try_recv().unwrap() {
            assert_eq!(start.value, LastActionOwned::NothingSinceStart);
        }

        let hold = bench.hold_supply(0, "bench").await;
        let held = value(open.recv().await);
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].who, "bench");
        // fed twenty times and more
        sleep(10_000 * MS).await;
        assert!(open.try_recv().unwrap().is_none(), "no traffic for a feed");
        assert!(last.try_recv().unwrap().is_none());

        hold.end(HoldEnd::Closed).send().await.unwrap();
        assert_eq!(
            value(open.recv().await),
            [] as [ww_lifecycle::OpenHoldOwned; 0]
        );
        let closed = (Event::Closed, path(SUPPLY_0), "bench".into(), Outcome::Done);
        let mut told = action(value(last.recv().await));
        if told.3 == Outcome::Acting {
            told = action(value(last.recv().await));
        }
        assert_eq!(told, closed);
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

        // another device with this flash, as after a restart: the choice is there before the first hold
        let bench = Bench::start("std_lifecycle/choice_after", flash).await;
        let levels = bench.levels().await.levels;
        assert_eq!(levels[0].without_host, WithoutHost::Stop);
        assert_eq!(levels[1].without_host, WithoutHost::KeepGoing);
        assert_eq!(levels[1].time, Some(ms(3000)));
        assert_eq!(levels[1].time_default, ms(2000));
        let hold = bench.client.supply(1).hold("bench").take().await.unwrap();
        assert_eq!(bench.open_holds().await[0].time, ms(3000));
        sleep(3100 * MS).await;
        let HoldStateOwned::Ended { record } = hold.feed().send().await.unwrap() else {
            panic!("still held");
        };
        assert_eq!(record.event, HoldEvent::Left);
        assert!(bench.writes().is_empty(), "the output stays");
        let kept = (Event::Lost, path(SUPPLY_1), "bench".into(), Outcome::Kept);
        assert_eq!(action(bench.last_action().await), kept);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn keep_going_counts_for_an_open_hold_and_a_time_for_the_next_one() {
    local(async {
        let bench = Bench::start("std_lifecycle/when", new_flash()).await;
        let hold = bench.client.supply(0).hold("bench").take().await.unwrap();
        let chosen = bench.choose(SUPPLY_0, Some(ms(500)), WithoutHost::KeepGoing);
        chosen.await.unwrap();
        assert_eq!(bench.open_holds().await[0].time, ms(2000), "as granted");

        // over the chosen time, under the granted one
        sleep(1500 * MS).await;
        assert_eq!(
            bench.last_action().await,
            LastActionOwned::NothingSinceStart
        );
        sleep(700 * MS).await;
        let kept = (Event::Lost, path(SUPPLY_0), "bench".into(), Outcome::Kept);
        assert_eq!(action(bench.last_action().await), kept);
        assert!(bench.writes().is_empty(), "the output stays");
        drop(hold);

        let _hold = bench.client.supply(0).hold("bench").take().await.unwrap();
        assert_eq!(bench.open_holds().await[0].time, ms(500));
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
        for level in [&[][..], &[0], &[1], &[1, 2], &[2, 0], &[9]] {
            let none = bench.choose(level, None, WithoutHost::Stop).await;
            assert_eq!(refused(none), ChoiceError::NoSuchLevel, "{level:?}");
        }
        let levels = bench.levels().await.levels;
        assert!(levels.iter().all(|l| l.time.is_none()));
        assert!(levels.iter().all(|l| l.without_host == WithoutHost::Stop));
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
