//! What [`ShownArms`](crate::ShownArms) reads of the table `Arms`, in the types of [`ww_lifecycle`].

use wire_weaver::lifecycle::{Instant, Place};
use wire_weaver::shrink_wrap::{ArrayString, UNib32};
use ww_arming::{Ended, NAME_LEN_MAX, Steps};
use ww_device::arming::Arms;
use ww_lifecycle::{Event, Outcome};
use ww_si::Millis;

/// The counters of a table.
#[derive(Clone, Copy)]
pub struct Changes {
    /// Counts what `last_action` shows
    pub(crate) last_action: u32,
    /// Counts what `open_holds` shows
    pub(crate) open_holds: u32,
}

impl Changes {
    pub(crate) const NONE: Self = Self {
        last_action: 0,
        open_holds: 0,
    };

    pub(crate) fn of<const PLACES: usize>(arms: &Arms<PLACES>) -> Self {
        Self {
            last_action: arms.end_changes(),
            open_holds: arms.armed_changes(),
        }
    }
}

/// The last action of a table.
pub struct Last {
    pub(crate) event: Event,
    /// `None` for the whole device
    pub(crate) place: Option<Place>,
    /// Empty for the whole device
    pub(crate) who: ArrayString<NAME_LEN_MAX>,
    pub(crate) ago: Millis<u32>,
    pub(crate) outcome: Outcome,
    pub(crate) failed: UNib32,
}

impl Last {
    /// `None` when nothing happened since the start.
    pub(crate) fn of<const PLACES: usize>(arms: &Arms<PLACES>, now: Instant) -> Option<Self> {
        let last = arms.last_end(now)?;
        Some(Self {
            event: match last.end.why {
                Ended::Closed => Event::Closed,
                Ended::TimeOver => Event::TimeOver,
                Ended::Lost => Event::Lost,
                Ended::Stopped => Event::Stopped,
                Ended::Left => Event::Left,
                Ended::GoingDown => Event::GoingDown,
                Ended::Start => Event::Start,
                Ended::Unknown(other) => Event::Unknown(other),
            },
            place: last.place,
            who: last.by,
            ago: last.ago,
            outcome: match last.end.steps {
                _ if last.end.kept => Outcome::Kept,
                _ if !last.end.done => Outcome::Acting,
                Steps::Fine => Outcome::Done,
                Steps::Failed => Outcome::StepFailed,
                Steps::Late => Outcome::StepLate,
                Steps::Unknown(other) => Outcome::Unknown(other),
            },
            failed: last.end.failed.get(),
        })
    }
}
