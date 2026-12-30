//! What a device shows of its held levels, and what a person may change about them (STD-149).
//!
//! A program holds a [level that declares it](https://docs.rs/wire_weaver) or arms it (`ww_arming::Arming`), and gives
//! signs of life. When they stop, the device brings the level to its safe state. [`LifecycleInfo`] shows this for the
//! whole device: what happened last, who has what now, and what a person chose for each level. An armed level is shown
//! as a held one.
//!
//! `ww_lifecycle_device` serves the trait in firmware and stores the choices.
//!
//! Nothing here has the token of a hold or the id of an arming: it proves whose the level is, and only the program and
//! the device know it.
#![cfg_attr(not(feature = "std"), no_std)]

use ww_api::prelude::*;
use ww_si::units::Item;
use ww_si::{Count, Index, Millis};

/// How long a device waits for a sign of life, or for how long something has been so.
pub type HoldTime = Millis<UNib32>;

/// One step on the path to a level: the id of an item, or an index of an array.
pub type PathId = Index<Item, UNib32>;

/// How many values could not be written.
pub type ValueCount = Count<Item, UNib32>;

// --8<-- [start:trait]
/// What the device did with its held levels, who holds them, and what a person chose for them.
#[ww_trait]
pub trait LifecycleInfo {
    /// The last time a hold ended or the device went down, whichever level it was. Sent when an action begins and when
    /// it is over. [`LastAction::Action`]'s `ago` is its age when the value was sent.
    property!(ro+observe last_action: LastAction<'i>);

    /// The levels that are held now. Sent when a hold is taken or ends, never for a sign of life.
    #[optional(holds)]
    property!(ro+observe open_holds: RefVec<'i, OpenHold<'i>>);

    /// What counts for each level that can be held, one entry per element of an array.
    #[optional(choices)]
    property!(ro+observe levels: LevelChoices<'i>);

    /// Stores what a person chose for the level at `level`: both the hold time and what happens without a host.
    ///
    /// The choice is stored before the answer. `without_host` counts at once, for an open hold too. `time` is what a
    /// program gets that asks for none, from the next hold on. `None` is the author's time.
    #[optional(choices)]
    #[errors(
        NoSuchLevel,
        KeepGoingNotAllowed,
        TimeOutOfRange,
        Full,
        StoreUnreadable,
        CommonError(Unsupported, Busy, Fault)
    )]
    #[effect(unprotect, persist)]
    fn set_level(
        level: RefVec<'i, PathId>,
        time: Option<HoldTime>,
        without_host: WithoutHost,
    ) -> Result<(), ChoiceError>;

    /// Forgets what was chosen for every level, also a store the device can't read. Every level stops without a host
    /// after this, and has the author's hold time.
    #[optional(choices)]
    #[errors(CommonError(Busy, Fault))]
    #[effect(destructive, unprotect, persist)]
    fn reset_levels();

    /// Stores the hold time a person chose for the level at `level`, and leaves what happens without a host.
    ///
    /// It is what a program gets that asks for none, from the next hold on. `None` is the author's time.
    #[since = "w1.1"]
    #[optional(choices)]
    #[errors(
        NoSuchLevel,
        TimeOutOfRange,
        Full,
        StoreUnreadable,
        CommonError(Busy, Fault)
    )]
    #[effect(persist)]
    fn set_time(level: RefVec<'i, PathId>, time: Option<HoldTime>) -> Result<(), ChoiceError>;

    /// Stores that the level at `level` goes to its safe state when its holder is lost, and leaves the hold time. It
    /// counts at once, for an open hold too.
    #[since = "w1.1"]
    #[optional(choices)]
    #[errors(NoSuchLevel, StoreUnreadable, CommonError(Busy, Fault))]
    #[effect(persist)]
    fn stop_without_host(level: RefVec<'i, PathId>) -> Result<(), ChoiceError>;

    /// Stores that the level at `level` keeps its outputs when its holder is lost, and leaves the hold time. It counts
    /// at once, for an open hold too.
    #[since = "w1.1"]
    #[optional(choices)]
    #[errors(
        NoSuchLevel,
        KeepGoingNotAllowed,
        Full,
        StoreUnreadable,
        CommonError(Busy, Fault)
    )]
    #[effect(unprotect, persist)]
    fn keep_going_without_host(level: RefVec<'i, PathId>) -> Result<(), ChoiceError>;
}
// --8<-- [end:trait]

/// The last action of a device.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq, Eq),
    ww_repr = nib
)]
pub enum LastAction<'i> {
    /// No hold ended since the device started, and every value of its start was written.
    NothingSinceStart,
    /// A hold ended, or the whole device acted.
    Action {
        /// What happened.
        event: Event,
        /// The level that was held, as its path from the root. Empty for the whole device.
        level: RefVec<'i, PathId>,
        /// Name of the program that held it. Empty for the whole device, and for a program that gave none.
        who: &'i str,
        /// How long ago it happened, when this was sent.
        ago: HoldTime,
        /// How it went.
        outcome: Outcome,
        /// Safe values that could not be written.
        failed: ValueCount,
    },
}

/// Why a device acted.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Copy, Debug, PartialEq, Eq),
    ww_repr = nib
)]
pub enum Event {
    /// The holder ended its hold.
    Closed,
    /// The holder was lost: its hub or its client library said that it is gone. A device with holds says this of
    /// every loss, also of [`TimeOver`](Self::TimeOver) and [`Stopped`](Self::Stopped).
    Lost,
    /// The holder left the level as it was.
    Left,
    /// The device was about to restart, take an update or lose its power.
    GoingDown,
    /// The device started, and not every value of its start could be written.
    Start,
    /// The program that armed the level gave no sign of life in time.
    #[since = "w1.1"]
    TimeOver,
    /// Somebody else ended the arming, such as a person in the hub.
    #[since = "w1.1"]
    Stopped,
}

/// How an action went.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Copy, Debug, PartialEq, Eq),
    ww_repr = nib
)]
pub enum Outcome {
    /// It is not over: a step runs or values wait to be written.
    Acting,
    /// The levels are in their safe state, except for the values that failed.
    Done,
    /// The outputs stayed as they were: the holder left them, or a person chose that they keep going.
    Kept,
    /// A step failed. The values were written all the same.
    StepFailed,
    /// The steps took longer than their limit. The values were written all the same.
    StepLate,
}

/// A level that is held.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq, Eq)
)]
pub struct OpenHold<'i> {
    /// Its path from the root.
    pub level: RefVec<'i, PathId>,
    /// Name of the program that holds it.
    pub who: &'i str,
    /// How long the device waits for a sign of life, as this hold was granted.
    pub time: HoldTime,
    /// How long ago the program took the level, when this was sent. `None` from a device that doesn't know: one with
    /// holds, or on `w1.0`.
    #[since = "w1.1"]
    #[default = None]
    pub ago: Option<HoldTime>,
}

/// What counts for the levels of a device.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq, Eq)
)]
pub struct LevelChoices<'i> {
    /// Whether the stored choices are in force.
    pub stored: StoreState,
    /// Every level that can be held.
    pub levels: RefVec<'i, LevelChoice<'i>>,
}

/// Whether a device read what was stored.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Copy, Debug, PartialEq, Eq),
    ww_repr = nib
)]
pub enum StoreState {
    /// The firmware has not read its store yet. Every level stops without a host.
    NotLoaded,
    /// The store was read. It holds nothing before the first choice.
    Loaded,
    /// The store can't be read. Every level stops without a host, until [LifecycleInfo::reset_levels] clears it.
    Unreadable,
}

/// What counts for one level.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq, Eq)
)]
pub struct LevelChoice<'i> {
    /// Its path from the root.
    pub level: RefVec<'i, PathId>,
    /// The hold time of the API's author, for a program that asks for none.
    pub time_default: HoldTime,
    /// The longest hold time of the level.
    pub time_max: HoldTime,
    /// The author allows [WithoutHost::KeepGoing].
    pub keep_going_allowed: bool,
    /// The hold time a person chose instead of `time_default`.
    pub time: Option<HoldTime>,
    /// What the level does when its holder is lost.
    pub without_host: WithoutHost,
    /// The shortest hold time a person can choose. `None` from a device on `w1.0`.
    #[since = "w1.1"]
    #[default = None]
    pub time_min: Option<HoldTime>,
}

/// What a level does when its holder is lost.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Copy, Debug, Default, PartialEq, Eq),
    ww_repr = nib
)]
pub enum WithoutHost {
    /// It goes to its safe state.
    #[default]
    Stop,
    /// It keeps its outputs.
    KeepGoing,
}

/// Why a choice was not stored. Nothing changed then.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq, Eq),
    display,
    ww_repr = unib32
)]
pub enum ChoiceError {
    /// No level at this path can be held
    NoSuchLevel,
    /// The API doesn't allow this level to keep going without a host
    KeepGoingNotAllowed,
    /// The hold time has to be from {min} to {max}
    TimeOutOfRange {
        /// The shortest hold time of any device.
        min: HoldTime,
        /// The level's `time_max`.
        max: HoldTime,
    },
    /// The device can't store a choice for another level, {max} at most
    Full {
        /// How many levels can differ from what the API says.
        max: ValueCount,
    },
    /// The stored choices can't be read, reset them first
    StoreUnreadable,
}

ww_api::api_error!(ChoiceError);
