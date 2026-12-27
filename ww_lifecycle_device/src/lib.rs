//! Device side of [`ww_lifecycle`] (STD-149): [`HeldLevels`] shows what the holds of a device do, stores what a person
//! chose for its levels, and applies it.
//!
//! ```ignore
//! static HOLDS: Holds<{ api_impl::PLACES }> = Holds::new();
//!
//! // a field of the backend, whose API has a level `lifecycle: ww_lifecycle::LifecycleInfo`
//! held: HeldLevels::new(&HOLDS, Key(2)),
//!
//! // before a server of the device runs, so before a hold can be taken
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
//! [stored] says what is kept and why it survives another version of the API.
#![no_std]

use embedded_storage_async::nor_flash::NorFlash;
use wire_weaver::GetResult;
use wire_weaver::lifecycle::{Instant, Level, Place, SAFE_PATH_LEN_MAX};
use wire_weaver::shrink_wrap::{
    BufReader, BufWriter, DeserializeShrinkWrap, Error as ShrinkWrapError, RefVec, RefVecBuilder,
    SerializeShrinkWrap, UNib32,
};
use ww_client_server::hold;
use ww_device::lifecycle::{FAILED_LEN, HoldTable, Holds, SERVERS_MAX, VALUES_LEN};
use ww_error::CommonError;
use ww_lifecycle::{
    ChoiceError, Event, HoldTime, LastAction, LevelChoice, LevelChoices, OpenHold, Outcome, PathId,
    StoreState, ValueCount, WithoutHost,
};
use ww_settings::{Debounce, Key, LoadReport, Settings, Store, StoreError};

pub mod stored;

use stored::{CHOICES_MAX, LifecycleSettings, NO_PATH, PathIds, Spot, Spots, hold_time};

/// Error of a call that stores a choice.
pub type SetError = wire_weaver::Error<'static, ChoiceError>;

/// Longest record of [`LifecycleSettings`]: a header of 13 bytes, then 15 for each choice at most.
pub const RECORD_LEN: usize = 144;

/// Bytes one held level takes in an answer at most: its path of [`SAFE_PATH_LEN_MAX`] numbers, a name of 16 bytes and
/// the hold time, or the path and what counts for the level.
pub const ENTRY_LEN: usize = 80; // spirit-level: allow(C0033) an array length has to be a usize

const _: () = assert!(
    SAFE_PATH_LEN_MAX == 8 && hold::HOLDER_NAME_LEN_MAX == 16,
    "`ENTRY_LEN` counts with these"
);

/// What an observer has to hear of, see [`HeldLevels::poll`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    /// [`LifecycleInfo::last_action`](ww_lifecycle::LifecycleInfo)
    pub last_action: bool,
    /// [`LifecycleInfo::open_holds`](ww_lifecycle::LifecycleInfo)
    pub open_holds: bool,
    /// [`LifecycleInfo::levels`](ww_lifecycle::LifecycleInfo)
    pub levels: bool,
}

/// The holds of a device as [`LifecycleInfo`](ww_lifecycle::LifecycleInfo) shows them.
///
/// A device that lets nobody change its levels uses it alone, and leaves the group `choices` of the trait out.
/// [`HeldLevels`] has one inside. The parameters are those of the table, so a
/// [`SmallHolds`](ww_device::lifecycle::SmallHolds) is shown as well.
pub struct ShownHolds<
    const PLACES: usize,
    const BYTES: usize = VALUES_LEN,
    const SERVERS: usize = SERVERS_MAX,
    const REPORT: usize = FAILED_LEN,
> {
    holds: &'static Holds<PLACES, BYTES, SERVERS, REPORT>,
    /// Empty before [`set_levels`](Self::set_levels)
    levels: &'static [Level],
    /// What [`poll`](Self::poll) saw last
    ends: u32,
    open_changes: u32,
    /// The path of the last action
    path: PathIds,
    /// The last list or name that was read, as its bytes
    list: [[u8; ENTRY_LEN]; PLACES],
}

impl<const PLACES: usize, const BYTES: usize, const SERVERS: usize, const REPORT: usize>
    ShownHolds<PLACES, BYTES, SERVERS, REPORT>
{
    /// Shows `holds`, without a level until [`set_levels`](Self::set_levels).
    pub const fn new(holds: &'static Holds<PLACES, BYTES, SERVERS, REPORT>) -> Self {
        Self {
            holds,
            levels: &[],
            ends: 0,
            open_changes: 0,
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
        let ends = self.holds.ends();
        let open_changes = self.holds.open_changes();
        Changed {
            last_action: core::mem::replace(&mut self.ends, ends) != ends,
            open_holds: core::mem::replace(&mut self.open_changes, open_changes) != open_changes,
            levels: false,
        }
    }

    /// The property `last_action`.
    pub fn last_action<D>(
        &mut self,
        now: Instant,
    ) -> GetResult<LastAction<'_>, CommonError<'_, D>> {
        let Some(last) = self.holds.last_action(now) else {
            return GetResult::Value(LastAction::NothingSinceStart);
        };
        let outcome = if last.kept {
            Outcome::Kept
        } else {
            outcome_of(last.progress)
        };
        let failed = last.failed.get();
        let event = event_of(last.event);
        if event == Event::Start && outcome == Outcome::Done && failed.0 == 0 {
            return GetResult::Value(LastAction::NothingSinceStart);
        }
        let spot = last.place.and_then(|place| self.spot(place));
        let who = last.who.as_str().as_bytes();
        let Some(name) = self.list.as_flattened_mut().get_mut(..who.len()) else {
            return no_room();
        };
        name.copy_from_slice(who);
        GetResult::Value(LastAction::Action {
            event,
            level: RefVec::Slice {
                slice: spot.map_or(&[], |spot| spot.path(&mut self.path)),
            },
            who: core::str::from_utf8(name).unwrap_or_default(),
            ago: hold_time(last.ago),
            outcome,
            failed: ValueCount::new(failed),
        })
    }

    /// The property `open_holds`.
    pub fn open_holds<D>(&mut self) -> GetResult<RefVec<'_, OpenHold<'_>>, CommonError<'_, D>> {
        let (holds, levels) = (self.holds, self.levels);
        let open = holds.open_holds().filter_map(|hold| {
            let spot = spot_of::<PLACES>(levels, hold.place)?;
            Some((spot, hold))
        });
        let written = write_list(self.list.as_flattened_mut(), open, |(spot, hold), wr| {
            let mut ids = NO_PATH;
            let entry = OpenHold {
                level: RefVec::Slice {
                    slice: spot.path(&mut ids),
                },
                who: hold.who.as_str(),
                time: hold_time(hold.time),
            };
            entry.ser_shrink_wrap(wr)
        });
        written.map_or_else(|_| no_room(), GetResult::Value)
    }

    fn spot(&self, place: Place) -> Option<Spot> {
        spot_of::<PLACES>(self.levels, place)
    }

    /// The levels of the device that have a place.
    fn spots(&self) -> impl Iterator<Item = Spot> + use<PLACES, BYTES, SERVERS, REPORT> {
        Spots::of(self.levels).filter(|spot| place_of::<PLACES>(*spot).is_some())
    }
}

fn outcome_of(progress: hold::HoldProgress) -> Outcome {
    match progress {
        hold::HoldProgress::Acting => Outcome::Acting,
        hold::HoldProgress::Done => Outcome::Done,
        hold::HoldProgress::StepFailed => Outcome::StepFailed,
        hold::HoldProgress::StepLate => Outcome::StepLate,
        hold::HoldProgress::Unknown(other) => Outcome::Unknown(other),
    }
}

fn event_of(event: hold::HoldEvent) -> Event {
    match event {
        hold::HoldEvent::Closed => Event::Closed,
        hold::HoldEvent::Lost => Event::Lost,
        hold::HoldEvent::Left => Event::Left,
        hold::HoldEvent::GoingDown => Event::GoingDown,
        hold::HoldEvent::Start => Event::Start,
        hold::HoldEvent::Unknown(other) => Event::Unknown(other),
    }
}

/// The holds of a device as [`LifecycleInfo`](ww_lifecycle::LifecycleInfo) shows them, and what a person chose for
/// them.
///
/// It is the only one that calls `set_time` and `set_without_host` of `holds`: each change sets every place anew.
pub struct HeldLevels<
    const PLACES: usize,
    const BYTES: usize = VALUES_LEN,
    const SERVERS: usize = SERVERS_MAX,
    const REPORT: usize = FAILED_LEN,
> {
    shown: ShownHolds<PLACES, BYTES, SERVERS, REPORT>,
    chosen: Settings<LifecycleSettings, RECORD_LEN>,
    state: StoreState,
    levels_changed: bool,
}

impl<const PLACES: usize, const BYTES: usize, const SERVERS: usize, const REPORT: usize>
    HeldLevels<PLACES, BYTES, SERVERS, REPORT>
{
    /// Every level as the API says, until [`load`](Self::load). `key` is that of the choices in the settings store.
    pub fn new(holds: &'static Holds<PLACES, BYTES, SERVERS, REPORT>, key: Key) -> Self {
        Self {
            shown: ShownHolds::new(holds),
            chosen: Settings::new(key, Debounce::default()),
            state: StoreState::NotLoaded,
            levels_changed: false,
        }
    }

    /// Reads the stored choices and applies them. `levels` is what the generated server's `levels()` returns.
    ///
    /// Call it before the first server of the device runs, so before a hold can be taken.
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
    pub async fn set_level<F: NorFlash, const B: usize, const K: usize>(
        &mut self,
        store: &mut Store<F, B, K>,
        path: &RefVec<'_, PathId>,
        time: Option<HoldTime>,
        without_host: WithoutHost,
    ) -> Result<(), SetError> {
        let spot = self.checked_spot(path, time, without_host)?;
        let mut other = self.with_choice(spot, time, without_host)?;
        // `other` has the choices before this one after it
        self.chosen
            .set(0, |chosen| core::mem::swap(chosen, &mut other));
        if let Err(error) = self.chosen.persist(store).await {
            self.chosen.set(0, |chosen| *chosen = other);
            return Err(store_fault(&error).into());
        }
        self.apply();
        Ok(())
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

    /// The property `open_holds`.
    pub fn open_holds<D>(&mut self) -> GetResult<RefVec<'_, OpenHold<'_>>, CommonError<'_, D>> {
        self.shown.open_holds()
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
            };
            entry.ser_shrink_wrap(wr)
        });
        let stored = self.state;
        levels.map_or_else(
            |_| no_room(),
            |levels| GetResult::Value(LevelChoices { stored, levels }),
        )
    }

    /// The level at `path`, when its choices can be stored and the API allows this one.
    fn checked_spot(
        &self,
        path: &RefVec<'_, PathId>,
        time: Option<HoldTime>,
        without_host: WithoutHost,
    ) -> Result<Spot, SetError> {
        match self.state {
            StoreState::Loaded => {}
            StoreState::NotLoaded => return Err(CommonError::Busy.into()),
            _ => return Err(ChoiceError::StoreUnreadable.into()),
        }
        // one of a later version of the API
        if matches!(without_host, WithoutHost::Unknown(_)) {
            return Err(CommonError::Unsupported.into());
        }
        let spot = self
            .shown
            .spots()
            .find(|spot| spot.is_at(path))
            .ok_or(ChoiceError::NoSuchLevel)?;
        if without_host == WithoutHost::KeepGoing && !spot.rule.keep_going {
            return Err(ChoiceError::KeepGoingNotAllowed.into());
        }
        if time.is_some_and(|time| !spot.takes(time)) {
            let (min, max) = spot.times();
            return Err(ChoiceError::TimeOutOfRange { min, max }.into());
        }
        Ok(spot)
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

    /// Tells the holds what counts for every level.
    fn apply(&mut self) {
        self.levels_changed = true;
        for spot in Spots::of(self.shown.levels) {
            let Some(place) = place_of::<PLACES>(spot) else {
                continue;
            };
            let (time, without_host) = spot.in_force(self.chosen.get());
            let time = time.map(|time| ww_si::Millis::new(time.get().0));
            self.shown.holds.set_time(place, time);
            self.shown.holds.set_without_host(
                place,
                match without_host {
                    WithoutHost::KeepGoing => hold::WithoutHost::KeepGoing,
                    _ => hold::WithoutHost::Stop,
                },
            );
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
