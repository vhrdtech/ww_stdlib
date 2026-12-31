//! What a device stores of a person's choices, and how it finds the level of each again.

use wire_weaver::lifecycle::{HoldRule, Level, SAFE_PATH_LEN_MAX};
use wire_weaver::prelude::*;
use wire_weaver::shrink_wrap::ArrayVec;
use ww_client_server::terms::HOLD_TIME_MIN;
use ww_lifecycle::{ChoiceError, HoldTime, PathId, WithoutHost};

/// Levels whose choices a device stores.
///
/// A later version may raise it: what is stored now still reads. It is never lowered.
pub const CHOICES_MAX: usize = 8;

/// Arrays a level can be under. Never lowered either.
pub const ARRAYS_MAX: usize = 2;

/// The choices of a person, as a group of the device's settings store.
#[derive(ww_settings::Settings, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct LifecycleSettings {
    /// The levels that differ from what the API says, in the order they were chosen.
    #[setting(slot = 0, default = ArrayVec::new())]
    pub levels: ArrayVec<StoredChoice, CHOICES_MAX>,
}

/// What a person chose for one level.
#[derive_shrink_wrap(
    borrowed,
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq, Eq)
)]
pub struct StoredChoice {
    /// Which level: the number of its [LevelKey](wire_weaver::lifecycle::LevelKey), made of the names on its path.
    pub level: u32,
    /// Which element, one index for each array on its path from the root. Empty outside an array.
    pub element: ArrayVec<PathId, ARRAYS_MAX>,
    /// The hold time of a program that asks for none, `None` for the author's.
    pub time: Option<HoldTime>,
    /// What the level does when its holder is lost.
    pub without_host: WithoutHost,
}

/// One element of a level, or the level itself outside an array.
#[derive(Clone, Copy)]
pub(crate) struct Spot {
    pub(crate) level: &'static Level,
    pub(crate) element: u32,
    /// The author's terms: only a level that can be held is one.
    pub(crate) rule: HoldRule,
}

/// Every one of some levels that can be held.
#[derive(Clone)]
pub(crate) struct Spots {
    levels: &'static [Level],
    element: u32,
}

impl Spots {
    pub(crate) const fn of(levels: &'static [Level]) -> Self {
        Self { levels, element: 0 }
    }
}

impl Iterator for Spots {
    type Item = Spot;

    // one copy for every loop over them: the size counts here, not the time
    #[inline(never)]
    fn next(&mut self) -> Option<Spot> {
        loop {
            let (level, rest) = self.levels.split_first()?;
            if let Some(rule) = level.hold
                && self.element < u32::from(level.elements.get())
            {
                let element = self.element;
                self.element += 1;
                return Some(Spot {
                    level,
                    element,
                    rule,
                });
            }
            self.levels = rest;
            self.element = 0;
        }
    }
}

/// Room for the path of a level.
pub(crate) type PathIds = [PathId; SAFE_PATH_LEN_MAX];

pub(crate) const NO_PATH: PathIds = [PathId::new(UNib32(0)); SAFE_PATH_LEN_MAX];

impl Spot {
    /// Its path from the root, in `ids`.
    #[inline(never)]
    pub(crate) fn path(self, ids: &mut PathIds) -> &[PathId] {
        let own = self.level.path;
        for (to, id) in ids.iter_mut().zip(own) {
            *to = PathId::new(UNib32(id.unwrap_or(self.element)));
        }
        &ids[..own.len().min(SAFE_PATH_LEN_MAX)]
    }

    pub(crate) fn is_at(self, path: &RefVec<'_, PathId>) -> bool {
        let mut ids = NO_PATH;
        let own = self.path(&mut ids);
        path.len() == own.len() && path.iter().zip(own).all(|(id, own)| id == Ok(*own))
    }

    /// The index of its element for each array on its path.
    fn indices(self) -> impl Iterator<Item = PathId> {
        let arrays = self.level.path.iter().filter(|id| id.is_none());
        arrays.map(move |_| PathId::new(UNib32(self.element)))
    }

    /// Whether `choice` was made for it, by any version of the API.
    #[inline(never)]
    pub(crate) fn is_of(self, choice: &StoredChoice) -> bool {
        choice.level == self.level.key.get()
            && self.indices().eq(choice.element.as_slice().iter().copied())
    }

    /// `None` for a level under more arrays than [`ARRAYS_MAX`].
    pub(crate) fn choice(
        self,
        time: Option<HoldTime>,
        without_host: WithoutHost,
    ) -> Option<StoredChoice> {
        let mut element = ArrayVec::new();
        for index in self.indices() {
            element.push(index).ok()?;
        }
        Some(StoredChoice {
            level: self.level.key.get(),
            element,
            time,
            without_host,
        })
    }

    /// The hold times a person can choose, the shortest and the longest.
    pub(crate) fn times(self) -> (HoldTime, HoldTime) {
        (hold_time(HOLD_TIME_MIN), hold_time(self.rule.time_max))
    }

    /// Whether the API allows a choice for it.
    pub(crate) fn check(
        self,
        time: Option<HoldTime>,
        without_host: WithoutHost,
    ) -> Result<(), ChoiceError> {
        if without_host == WithoutHost::KeepGoing && !self.rule.keep_going {
            return Err(ChoiceError::KeepGoingNotAllowed);
        }
        if time.is_some_and(|time| !self.takes(time)) {
            let (min, max) = self.times();
            return Err(ChoiceError::TimeOutOfRange { min, max });
        }
        Ok(())
    }

    fn takes(self, time: HoldTime) -> bool {
        let (min, max) = self.times();
        (min.get().0..=max.get().0).contains(&time.get().0)
    }

    /// What counts of the choice in `stored`: nothing of what the API doesn't allow, or no longer.
    #[inline(never)]
    pub(crate) fn in_force(self, stored: &LifecycleSettings) -> (Option<HoldTime>, WithoutHost) {
        let mut choices = stored.levels.as_slice().iter();
        let Some(choice) = choices.find(|choice| self.is_of(choice)) else {
            return (None, WithoutHost::Stop);
        };
        let without_host = match choice.without_host {
            WithoutHost::KeepGoing if self.rule.keep_going => WithoutHost::KeepGoing,
            _ => WithoutHost::Stop,
        };
        (choice.time.filter(|time| self.takes(*time)), without_host)
    }
}

pub(crate) fn hold_time(time: ww_si::Millis<u32>) -> HoldTime {
    HoldTime::new(UNib32(time.get()))
}
