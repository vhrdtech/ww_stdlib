//! The tables a device keeps its levels in, as [`Shown`](crate::Shown) and [`Chosen`](crate::Chosen) read them.

use wire_weaver::lifecycle::{Instant, Place};
#[cfg(feature = "arming")]
use wire_weaver::shrink_wrap::ArrayString;
use wire_weaver::shrink_wrap::UNib32;
use ww_client_server::hold::{self, Millis};
#[cfg(feature = "arming")]
use ww_device::arming::Arms;
use ww_device::lifecycle::{HoldTable, HolderName, Holds};
use ww_lifecycle::{Event, Outcome};

/// The table of a device's levels: `Holds`, or `Arms` with the feature `arming`.
///
/// It can't be implemented elsewhere: its module is private.
pub trait LevelTable: 'static {
    /// The name of a program, as the table keeps it: a copy in another type costs flash.
    type Name: ProgramName;

    /// Counts what `last_action` shows, and what `open_holds` does.
    fn changes(&self) -> Changes;

    /// What happened last, `None` when nothing did since the start.
    fn last(&self, now: Instant) -> Option<Last<Self::Name>>;

    /// What counts for `place`: the hold time of a program that asks for none, and what happens without one.
    fn choose(&self, place: Place, time: Option<Millis<u32>>, without_host: hold::WithoutHost);
}

/// The name of a program in a table.
pub trait ProgramName {
    /// The name, empty for the device itself.
    fn text(&self) -> &str;
}

impl ProgramName for HolderName {
    fn text(&self) -> &str {
        self.as_str()
    }
}

#[cfg(feature = "arming")]
impl<const LEN: usize> ProgramName for ArrayString<LEN> {
    fn text(&self) -> &str {
        self.as_str()
    }
}

/// The counters of a table.
#[derive(Clone, Copy)]
pub struct Changes {
    pub(crate) last_action: u32,
    pub(crate) open_holds: u32,
}

impl Changes {
    pub(crate) const NONE: Self = Self {
        last_action: 0,
        open_holds: 0,
    };
}

/// The last action of a table.
pub struct Last<N> {
    pub(crate) event: Event,
    /// `None` for the whole device
    pub(crate) place: Option<Place>,
    pub(crate) who: N,
    pub(crate) ago: Millis<u32>,
    pub(crate) outcome: Outcome,
    pub(crate) failed: UNib32,
}

impl<const PLACES: usize, const BYTES: usize, const SERVERS: usize, const REPORT: usize> LevelTable
    for Holds<PLACES, BYTES, SERVERS, REPORT>
{
    type Name = HolderName;

    fn changes(&self) -> Changes {
        Changes {
            last_action: self.ends(),
            open_holds: self.open_changes(),
        }
    }

    fn last(&self, now: Instant) -> Option<Last<Self::Name>> {
        let last = self.last_action(now)?;
        Some(Last {
            event: match last.event {
                hold::HoldEvent::Closed => Event::Closed,
                hold::HoldEvent::Lost => Event::Lost,
                hold::HoldEvent::Left => Event::Left,
                hold::HoldEvent::GoingDown => Event::GoingDown,
                hold::HoldEvent::Start => Event::Start,
                hold::HoldEvent::Unknown(other) => Event::Unknown(other),
            },
            place: last.place,
            who: last.who,
            ago: last.ago,
            outcome: match last.progress {
                _ if last.kept => Outcome::Kept,
                hold::HoldProgress::Acting => Outcome::Acting,
                hold::HoldProgress::Done => Outcome::Done,
                hold::HoldProgress::StepFailed => Outcome::StepFailed,
                hold::HoldProgress::StepLate => Outcome::StepLate,
                hold::HoldProgress::Unknown(other) => Outcome::Unknown(other),
            },
            failed: last.failed.get(),
        })
    }

    fn choose(&self, place: Place, time: Option<Millis<u32>>, without_host: hold::WithoutHost) {
        self.set_time(place, time);
        self.set_without_host(place, without_host);
    }
}

#[cfg(feature = "arming")]
impl<const PLACES: usize> LevelTable for Arms<PLACES> {
    type Name = ArrayString<{ ww_arming::NAME_LEN_MAX }>;

    fn changes(&self) -> Changes {
        let changes = Arms::changes(self);
        Changes {
            last_action: changes,
            open_holds: changes,
        }
    }

    fn last(&self, now: Instant) -> Option<Last<Self::Name>> {
        use ww_arming::{Ended, Steps};

        let last = self.last_end(now)?;
        Some(Last {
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

    fn choose(&self, place: Place, time: Option<Millis<u32>>, without_host: hold::WithoutHost) {
        self.set_time(place, time);
        self.set_without_host(place, without_host);
    }
}
