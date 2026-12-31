//! Device side of [`ww_lifecycle`] (STD-149): [`ArmedLevels`] shows which levels of a device programs have armed
//! through `ww_arming::Arming`, stores what a person chose for its levels, and applies it.
//!
//! ```ignore
//! static ARMS: Arms<{ api_impl::PLACES }> = Arms::new(&api_impl::ARMING);
//!
//! // a field of the backend, whose API has a level `lifecycle: ww_lifecycle::LifecycleInfo`
//! held: ArmedLevels::new(&ARMS, Key(2)),
//!
//! // before a server of the device runs, so before a level can be armed
//! let levels = board.levels();
//! board.held.load(levels, &mut board.store).await?;
//!
//! // after each request or timer, before poll_properties
//! let changed = board.held.poll();
//! if changed.last_action { board.mark_changed_lifecycle_last_action() }
//! if changed.open_holds { board.mark_changed_lifecycle_open_holds() }
//! if changed.levels { board.mark_changed_lifecycle_levels() }
//! ```
//!
//! A device whose programs took holds before keeps the stored choices, when its levels keep their names.
//!
//! [stored] says what is kept and why it survives another version of the API.
#![no_std]

use embedded_storage_async::nor_flash::NorFlash;
use wire_weaver::GetResult;
use wire_weaver::lifecycle::{Instant, Level, Place, SAFE_PATH_LEN_MAX};
use wire_weaver::shrink_wrap::{
    BufReader, BufWriter, DeserializeShrinkWrap, Error as ShrinkWrapError, RefVec, RefVecBuilder,
    SerializeShrinkWrap, UNib32,
};
use ww_client_server::terms;
use ww_device::arming::Arms;
use ww_error::CommonError;
use ww_lifecycle::{
    ChoiceError, Event, HoldTime, LastAction, LevelChoice, LevelChoices, OpenHold, Outcome, PathId,
    StoreState, ValueCount, WithoutHost,
};
use ww_settings::{Debounce, Key, LoadReport, Settings, Store, StoreError};

pub mod stored;
mod table;

use stored::{CHOICES_MAX, LifecycleSettings, NO_PATH, PathIds, Spot, Spots, hold_time};
use table::{Changes, Last};

/// Error of a call that stores a choice.
pub type SetError = wire_weaver::Error<'static, ChoiceError>;

/// Longest record of [`LifecycleSettings`]: a header of 13 bytes, then 15 for each choice at most.
pub const RECORD_LEN: usize = 144;

/// Bytes one armed level takes in an answer at most: its path of [`SAFE_PATH_LEN_MAX`] numbers, a name of 16 bytes, the
/// hold time and the age, or the path and what counts for the level.
pub const ENTRY_LEN: usize = 80; // spirit-level: allow(C0033) an array length has to be a usize

const _: () = assert!(
    SAFE_PATH_LEN_MAX == 8 && ww_arming::NAME_LEN_MAX == 16,
    "`ENTRY_LEN` counts with these"
);

/// What an observer has to hear of, see [`ArmedLevels::poll`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    /// [`LifecycleInfo::last_action`](ww_lifecycle::LifecycleInfo)
    pub last_action: bool,
    /// [`LifecycleInfo::open_holds`](ww_lifecycle::LifecycleInfo)
    pub open_holds: bool,
    /// [`LifecycleInfo::levels`](ww_lifecycle::LifecycleInfo)
    pub levels: bool,
}

/// The armed levels of a device as [`LifecycleInfo`](ww_lifecycle::LifecycleInfo) shows them.
///
/// A device that lets nobody change its levels uses it alone, and leaves the group `choices` of the trait out.
/// [`ArmedLevels`] has one inside.
pub struct ShownArms<const PLACES: usize> {
    arms: &'static Arms<PLACES>,
    /// Empty before [`set_levels`](Self::set_levels)
    levels: &'static [Level],
    /// What [`poll`](Self::poll) saw last
    seen: Changes,
    /// The path of the last action
    path: PathIds,
    /// The last list or name that was read, as its bytes
    list: [[u8; ENTRY_LEN]; PLACES],
}

impl<const PLACES: usize> ShownArms<PLACES> {
    /// Shows `arms`, without a level until [`set_levels`](Self::set_levels).
    pub const fn new(arms: &'static Arms<PLACES>) -> Self {
        Self {
            arms,
            levels: &[],
            seen: Changes::NONE,
            path: NO_PATH,
            list: [[0; ENTRY_LEN]; PLACES],
        }
    }

    /// The levels of the device: what the generated server's `levels()` returns. Call it before a server runs.
    pub const fn set_levels(&mut self, levels: &'static [Level]) {
        self.levels = levels;
    }

    /// What changed since the last call. Call it before `poll_properties`, and mark what it says as changed.
    pub fn poll(&mut self) -> Changed {
        let now = Changes::of(self.arms);
        let seen = core::mem::replace(&mut self.seen, now);
        Changed {
            last_action: seen.last_action != now.last_action,
            open_holds: seen.open_holds != now.open_holds,
            levels: false,
        }
    }

    /// The property `last_action`.
    pub fn last_action<D>(
        &mut self,
        now: Instant,
    ) -> GetResult<LastAction<'_>, CommonError<'_, D>> {
        let Some(last) = Last::of(self.arms, now) else {
            return GetResult::Value(LastAction::NothingSinceStart);
        };
        if last.event == Event::Start && last.outcome == Outcome::Done && last.failed.0 == 0 {
            return GetResult::Value(LastAction::NothingSinceStart);
        }
        let spot = last.place.and_then(|place| self.spot(place));
        let who = last.who.as_str().as_bytes();
        let Some(name) = self.list.as_flattened_mut().get_mut(..who.len()) else {
            return no_room();
        };
        name.copy_from_slice(who);
        GetResult::Value(LastAction::Action {
            event: last.event,
            level: RefVec::Slice {
                slice: spot.map_or(&[], |spot| spot.path(&mut self.path)),
            },
            who: core::str::from_utf8(name).unwrap_or_default(),
            ago: hold_time(last.ago),
            outcome: last.outcome,
            failed: ValueCount::new(last.failed),
        })
    }

    /// The property `open_holds`: the levels that programs have armed.
    pub fn open_holds<D>(
        &mut self,
        now: Instant,
    ) -> GetResult<RefVec<'_, OpenHold<'_>>, CommonError<'_, D>> {
        let levels = self.levels;
        let armed = self.arms.armed(now).filter_map(|armed| {
            let spot = spot_of::<PLACES>(levels, armed.place)?;
            Some((spot, armed))
        });
        let written = write_list(self.list.as_flattened_mut(), armed, |(spot, armed), wr| {
            let mut ids = NO_PATH;
            let entry = OpenHold {
                level: RefVec::Slice {
                    slice: spot.path(&mut ids),
                },
                who: armed.by.as_str(),
                time: hold_time(armed.time),
                ago: Some(hold_time(armed.ago)),
            };
            entry.ser_shrink_wrap(wr)
        });
        written.map_or_else(|_| no_room(), GetResult::Value)
    }

    fn spot(&self, place: Place) -> Option<Spot> {
        spot_of::<PLACES>(self.levels, place)
    }

    /// The levels of the device that have a place.
    fn spots(&self) -> impl Iterator<Item = Spot> + use<PLACES> {
        Spots::of(self.levels).filter(|spot| place_of::<PLACES>(*spot).is_some())
    }
}

/// What a person changes about a level.
#[derive(Clone, Copy)]
struct Change {
    time: NewTime,
    /// `None` stays as it is
    without_host: Option<WithoutHost>,
}

/// The hold time in a [`Change`].
#[derive(Clone, Copy)]
enum NewTime {
    Same,
    /// `None` is the author's time
    Set(Option<HoldTime>),
}

/// The armed levels of a device as [`LifecycleInfo`](ww_lifecycle::LifecycleInfo) shows them, and what a person chose
/// for them.
///
/// It is the only one that calls `set_time` and `set_without_host` of the table: each change sets every place anew.
pub struct ArmedLevels<const PLACES: usize> {
    shown: ShownArms<PLACES>,
    chosen: Settings<LifecycleSettings, RECORD_LEN>,
    state: StoreState,
    levels_changed: bool,
}

impl<const PLACES: usize> ArmedLevels<PLACES> {
    /// Every level as the API says, until [`load`](Self::load). `key` is that of the choices in the settings store.
    pub fn new(arms: &'static Arms<PLACES>, key: Key) -> Self {
        Self {
            shown: ShownArms::new(arms),
            chosen: Settings::new(key, Debounce::default()),
            state: StoreState::NotLoaded,
            levels_changed: false,
        }
    }

    /// Reads the stored choices and applies them. `levels` is what the generated server's `levels()` returns.
    ///
    /// Call it before the first server of the device runs, so before a level can be armed.
    ///
    /// # Errors
    ///
    /// When the flash fails. The device can go on: every level stops without a host then, and the `levels` property
    /// says [`StoreState::Unreadable`], as it does for a record that this firmware can't read.
    pub async fn load<F: NorFlash, const B: usize, const K: usize>(
        &mut self,
        levels: &'static [Level],
        store: &mut Store<F, B, K>,
    ) -> Result<LoadReport, ww_settings::Error<F::Error>> {
        self.shown.set_levels(levels);
        let report = self.chosen.load(store).await;
        self.state = match &report {
            Ok(report) if report.unreadable.is_none() && report.stats.bad_fields == 0 => {
                StoreState::Loaded
            }
            _ => StoreState::Unreadable,
        };
        self.apply();
        report
    }

    /// Stores what a person chose for the level at `path` and applies it:
    /// [`LifecycleInfo::set_level`](ww_lifecycle::LifecycleInfo).
    ///
    /// # Errors
    ///
    /// When the API doesn't allow the choice, or it can't be stored. Nothing changed then.
    pub fn set_level<F: NorFlash, const B: usize, const K: usize>(
        &mut self,
        store: &mut Store<F, B, K>,
        path: &RefVec<'_, PathId>,
        time: Option<HoldTime>,
        without_host: WithoutHost,
    ) -> impl Future<Output = Result<(), SetError>> {
        self.change(
            store,
            path,
            Change {
                time: NewTime::Set(time),
                without_host: Some(without_host),
            },
        )
    }

    /// Stores the hold time a person chose for the level at `path` and applies it:
    /// [`LifecycleInfo::set_time`](ww_lifecycle::LifecycleInfo). What happens without a host stays.
    ///
    /// # Errors
    ///
    /// When the API doesn't allow the time, or it can't be stored. Nothing changed then.
    pub fn set_time<F: NorFlash, const B: usize, const K: usize>(
        &mut self,
        store: &mut Store<F, B, K>,
        path: &RefVec<'_, PathId>,
        time: Option<HoldTime>,
    ) -> impl Future<Output = Result<(), SetError>> {
        self.change(
            store,
            path,
            Change {
                time: NewTime::Set(time),
                without_host: None,
            },
        )
    }

    /// Stores that the level at `path` goes to its safe state without a host, and applies it:
    /// [`LifecycleInfo::stop_without_host`](ww_lifecycle::LifecycleInfo). The hold time stays.
    ///
    /// # Errors
    ///
    /// When no level at `path` can be armed, or the choice can't be stored. Nothing changed then.
    pub fn stop_without_host<F: NorFlash, const B: usize, const K: usize>(
        &mut self,
        store: &mut Store<F, B, K>,
        path: &RefVec<'_, PathId>,
    ) -> impl Future<Output = Result<(), SetError>> {
        self.change(
            store,
            path,
            Change {
                time: NewTime::Same,
                without_host: Some(WithoutHost::Stop),
            },
        )
    }

    /// Stores that the level at `path` keeps its outputs without a host, and applies it:
    /// [`LifecycleInfo::keep_going_without_host`](ww_lifecycle::LifecycleInfo). The hold time stays.
    ///
    /// # Errors
    ///
    /// When the API doesn't allow this level to keep going, or the choice can't be stored. Nothing changed then.
    pub fn keep_going_without_host<F: NorFlash, const B: usize, const K: usize>(
        &mut self,
        store: &mut Store<F, B, K>,
        path: &RefVec<'_, PathId>,
    ) -> impl Future<Output = Result<(), SetError>> {
        self.change(
            store,
            path,
            Change {
                time: NewTime::Same,
                without_host: Some(WithoutHost::KeepGoing),
            },
        )
    }

    /// Stores what counts for the level at `path` from now on and applies it, when the API allows it. The one future
    /// of all calls that store a choice, so a firmware has its code once.
    async fn change<F: NorFlash, const B: usize, const K: usize>(
        &mut self,
        store: &mut Store<F, B, K>,
        path: &RefVec<'_, PathId>,
        change: Change,
    ) -> Result<(), SetError> {
        let mut before = LifecycleSettings::default();
        self.take(path, change, &mut before)?;
        if let Err(error) = self.chosen.persist(store).await {
            self.swap(&mut before);
            return Err(store_fault(&error).into());
        }
        self.apply();
        Ok(())
    }

    /// Takes `change` for the level at `path`, when the API allows it. `before` gets the choices before it.
    // its frame is gone before the choices are written, which needs a deep stack itself
    #[inline(never)]
    fn take(
        &mut self,
        path: &RefVec<'_, PathId>,
        change: Change,
        before: &mut LifecycleSettings,
    ) -> Result<(), SetError> {
        *before = self.changed(path, change)?;
        self.swap(before);
        Ok(())
    }

    /// The choices for `other`, and `other` for them.
    #[inline(never)]
    fn swap(&mut self, other: &mut LifecycleSettings) {
        self.chosen.set(0, |chosen| core::mem::swap(chosen, other));
    }

    /// The choices with `change` made for the level at `path`, when the API allows it.
    fn changed(
        &self,
        path: &RefVec<'_, PathId>,
        change: Change,
    ) -> Result<LifecycleSettings, SetError> {
        self.check_store()?;
        // one of a later version of the API
        if matches!(change.without_host, Some(WithoutHost::Unknown(_))) {
            return Err(CommonError::Unsupported.into());
        }
        let spot = self.spot_at(path)?;
        let (time, without_host) = spot.in_force(self.chosen.get());
        let time = match change.time {
            NewTime::Same => time,
            NewTime::Set(new) => new,
        };
        let without_host = change.without_host.unwrap_or(without_host);
        spot.check(time, without_host)?;
        Ok(self.with_choice(spot, time, without_host)?)
    }

    /// Forgets every choice, also a record that can't be read:
    /// [`LifecycleInfo::reset_levels`](ww_lifecycle::LifecycleInfo).
    ///
    /// # Errors
    ///
    /// When the flash fails. Every level is as the API says all the same, until the next start.
    pub async fn reset_levels<F: NorFlash, const B: usize, const K: usize>(
        &mut self,
        store: &mut Store<F, B, K>,
    ) -> Result<(), CommonError<'static>> {
        self.chosen.reset_to_defaults(0);
        let written = self.chosen.persist(store).await;
        self.state = match &written {
            Ok(_) => StoreState::Loaded,
            Err(_) => StoreState::Unreadable,
        };
        self.apply();
        written.map(|_| ()).map_err(|error| store_fault(&error))
    }

    /// What changed since the last call. Call it before `poll_properties`, and mark what it says as changed.
    pub fn poll(&mut self) -> Changed {
        Changed {
            levels: core::mem::take(&mut self.levels_changed),
            ..self.shown.poll()
        }
    }

    /// The property `last_action`.
    pub fn last_action<D>(
        &mut self,
        now: Instant,
    ) -> GetResult<LastAction<'_>, CommonError<'_, D>> {
        self.shown.last_action(now)
    }

    /// The property `open_holds`: the levels that programs have armed.
    pub fn open_holds<D>(
        &mut self,
        now: Instant,
    ) -> GetResult<RefVec<'_, OpenHold<'_>>, CommonError<'_, D>> {
        self.shown.open_holds(now)
    }

    /// The property `levels`.
    pub fn levels<D>(&mut self) -> GetResult<LevelChoices<'_>, CommonError<'_, D>> {
        let (spots, chosen) = (self.shown.spots(), self.chosen.get());
        let levels = write_list(self.shown.list.as_flattened_mut(), spots, |spot, wr| {
            let (time, without_host) = spot.in_force(chosen);
            let mut ids = NO_PATH;
            let entry = LevelChoice {
                level: RefVec::Slice {
                    slice: spot.path(&mut ids),
                },
                time_default: hold_time(spot.rule.time),
                time_max: hold_time(spot.rule.time_max),
                keep_going_allowed: spot.rule.keep_going,
                time,
                without_host,
                time_min: Some(spot.times().0),
            };
            entry.ser_shrink_wrap(wr)
        });
        let stored = self.state;
        levels.map_or_else(
            |_| no_room(),
            |levels| GetResult::Value(LevelChoices { stored, levels }),
        )
    }

    /// Whether a choice can be stored: the ones before it were read.
    fn check_store(&self) -> Result<(), SetError> {
        match self.state {
            StoreState::Loaded => Ok(()),
            StoreState::NotLoaded => Err(CommonError::Busy.into()),
            _ => Err(ChoiceError::StoreUnreadable.into()),
        }
    }

    /// The level at `path`.
    fn spot_at(&self, path: &RefVec<'_, PathId>) -> Result<Spot, ChoiceError> {
        let mut spots = self.shown.spots();
        spots
            .find(|spot| spot.is_at(path))
            .ok_or(ChoiceError::NoSuchLevel)
    }

    /// The choices with this one in place of an older one for the same level. One that is what the API says is none.
    fn with_choice(
        &self,
        spot: Spot,
        time: Option<HoldTime>,
        without_host: WithoutHost,
    ) -> Result<LifecycleSettings, ChoiceError> {
        let new = if time.is_some() || without_host != WithoutHost::Stop {
            let choice = spot.choice(time, without_host);
            Some(choice.ok_or(ChoiceError::NoSuchLevel)?)
        } else {
            None
        };
        let old = self.chosen.get().levels.as_slice();
        let is_own = old.iter().any(|choice| spot.is_of(choice));
        // room is made only from the oldest level that this API doesn't have
        let mut drops_one = new.is_some() && !is_own && old.len() == CHOICES_MAX;
        let mut next = LifecycleSettings::default();
        for choice in old {
            if spot.is_of(choice) {
                continue;
            }
            if drops_one && !Spots::of(self.shown.levels).any(|spot| spot.is_of(choice)) {
                drops_one = false;
                continue;
            }
            // as long as the list it comes from
            _ = next.levels.push(choice.clone());
        }
        if let Some(new) = new
            && next.levels.push(new).is_err()
        {
            return Err(ChoiceError::Full {
                max: ValueCount::new(UNib32(CHOICES_MAX as u32)),
            });
        }
        Ok(next)
    }

    /// Tells the table what counts for every level.
    fn apply(&mut self) {
        self.levels_changed = true;
        for spot in Spots::of(self.shown.levels) {
            let Some(place) = place_of::<PLACES>(spot) else {
                continue;
            };
            let (time, without_host) = spot.in_force(self.chosen.get());
            let time = time.map(|time| ww_si::Millis::new(time.get().0));
            let without_host = match without_host {
                WithoutHost::KeepGoing => terms::WithoutHost::KeepGoing,
                _ => terms::WithoutHost::Stop,
            };
            self.shown.arms.set_time(place, time);
            self.shown.arms.set_without_host(place, without_host);
        }
    }
}

/// What a call answers when the choices were not stored.
fn store_fault<E>(error: &ww_settings::Error<E>) -> CommonError<'static> {
    let code = match error {
        ww_settings::Error::Store(StoreError::Flash(_)) => FAULT_FLASH,
        _ => FAULT_NO_SPACE,
    };
    CommonError::Fault { code }
}

/// `Fault` code: the flash failed.
pub const FAULT_FLASH: u32 = 1;

/// `Fault` code: a value of the trait is longer than [`ENTRY_LEN`] says.
pub const FAULT_NO_ROOM: u32 = 2;

/// `Fault` code: the store or its pages are too small for the choices.
pub const FAULT_NO_SPACE: u32 = 3;

/// What a getter answers when a value is longer than [`ENTRY_LEN`] says.
const fn no_room<T, D>() -> GetResult<T, CommonError<'static, D>> {
    GetResult::GetError(CommonError::Fault {
        code: FAULT_NO_ROOM,
    })
}

/// The place of `spot` in a table of `PLACES`.
fn place_of<const PLACES: usize>(spot: Spot) -> Option<Place> {
    let place = spot.level.place(spot.element)?;
    (place.number() < PLACES).then_some(place)
}

fn spot_of<const PLACES: usize>(levels: &'static [Level], place: Place) -> Option<Spot> {
    Spots::of(levels).find(|spot| place_of::<PLACES>(*spot) == Some(place))
}

/// Writes one entry for each of `items` into `buf`, and reads it as a list.
fn write_list<'b, I, T>(
    buf: &'b mut [u8],
    items: impl Iterator<Item = I>,
    mut entry: impl FnMut(&I, &mut BufWriter<'_>) -> Result<(), ShrinkWrapError>,
) -> Result<RefVec<'b, T>, ShrinkWrapError>
where
    T: SerializeShrinkWrap + DeserializeShrinkWrap<'b>,
{
    let mut wr = BufWriter::new(buf);
    let mut list = RefVecBuilder::<T>::new(&mut wr)?;
    for item in items {
        list.push_with(&mut wr, |wr| entry(&item, wr))?;
    }
    list.finish(&mut wr)?;
    RefVec::des_shrink_wrap(&mut BufReader::new(wr.finish_and_take()?))
}
