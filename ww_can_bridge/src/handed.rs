//! What became of the frames handed to the device, by its TX events.

use std::collections::VecDeque;
use std::hash::{BuildHasher as _, RandomState};
use std::io;

use tokio::sync::watch;
use wire_weaver::shrink_wrap::UNib32;
use wire_weaver_client::can::TakeBack;
use ww_can_bus::{TxMarker, TxOutcome};

/// Frames that wait for their event at most. A device reports each frame soon, so more mean that it reports none.
const WAITING_MAX: usize = 4096;

/// The frames handed to the device whose outcome is not known yet.
pub(crate) struct Handed {
    state: watch::Sender<State>,
}

struct State {
    /// Markers of the frames without an event, the oldest first
    waiting: VecDeque<u32>,
    next: u32,
    /// A frame did not get on the bus, and no [`Handed::take_back`] told so yet
    is_unsent: bool,
    /// Why the outcome of frames is not known any more, or never was
    broken: Option<String>,
}

impl Handed {
    /// Markers start at a random number: a late event for a frame of an earlier connection then names no frame of this
    /// one.
    pub(crate) fn new() -> Self {
        let random = RandomState::new().hash_one(0_u8) >> 32;
        Self::starting_at(u32::try_from(random).expect("32 bits are left"))
    }

    fn starting_at(next: u32) -> Self {
        Self {
            state: watch::Sender::new(State {
                waiting: VecDeque::new(),
                next,
                is_unsent: false,
                broken: None,
            }),
        }
    }

    /// Counts a frame as handed to the device, and gives the marker to send with it. `None` when nothing tells its
    /// outcome.
    pub(crate) fn hand(&self) -> Option<TxMarker> {
        let mut marker = None;
        self.state.send_modify(|state| {
            if state.waiting.len() == WAITING_MAX {
                state.break_off("the device doesn't report the frames it sent");
            }
            if state.broken.is_none() {
                state.waiting.push_back(state.next);
                marker = Some(TxMarker(UNib32(state.next)));
                state.next = state.next.wrapping_add(1);
            }
        });
        marker
    }

    /// The event of the frame with `marker`. A frame counts as sent by [`TxOutcome::Sent`] alone.
    pub(crate) fn report(&self, marker: Option<TxMarker>, outcome: TxOutcome) {
        let Some(TxMarker(UNib32(marker))) = marker else {
            return;
        };
        self.state.send_if_modified(|state| {
            let Some(at) = state.waiting.iter().position(|m| *m == marker) else {
                return false;
            };
            state.waiting.remove(at);
            state.is_unsent |= outcome != TxOutcome::Sent;
            true
        });
    }

    /// Events were lost: what became of the frames that wait is unknown.
    pub(crate) fn lost_events(&self) {
        self.state.send_if_modified(|state| {
            let is_ours = !state.waiting.is_empty();
            if is_ours {
                state.break_off("the device's report of a sent frame was lost");
            }
            is_ours
        });
    }

    /// No outcome is known from here on, because of `reason`.
    pub(crate) fn break_off(&self, reason: &str) {
        self.state.send_modify(|state| state.break_off(reason));
    }

    /// Waits until every frame was on the bus. A frame that the device dropped keeps this waiting until
    /// [`Handed::take_back`] told so. Cancel-safe.
    pub(crate) async fn settled(&self) -> io::Result<()> {
        let mut changes = self.state.subscribe();
        let is_done = |state: &State| {
            state.broken.is_some() || (state.waiting.is_empty() && !state.is_unsent)
        };
        let state = changes.wait_for(is_done).await.map_err(io::Error::other)?;
        state.check()
    }

    /// Waits until the outcome of every frame is known, or can't be. Cancel-safe.
    pub(crate) async fn known(&self) {
        let mut changes = self.state.subscribe();
        let known = changes.wait_for(|state| state.broken.is_some() || state.waiting.is_empty());
        // it fails only without a sender, and `self` holds that
        drop(known.await);
    }

    /// Whether the frames were all on the bus, once the outcome of each is known; `None` before.
    pub(crate) fn take_back(&self) -> io::Result<Option<TakeBack>> {
        let mut found = Ok(None);
        self.state.send_if_modified(|state| {
            found = state.check().map(|()| {
                if !state.waiting.is_empty() {
                    None
                } else if state.is_unsent {
                    Some(TakeBack::Dropped)
                } else {
                    Some(TakeBack::Sent)
                }
            });
            matches!(found, Ok(Some(_))) && std::mem::take(&mut state.is_unsent)
        });
        found
    }

    /// Why the outcome of frames is not known, if it isn't.
    pub(crate) fn broken(&self) -> Option<String> {
        self.state.borrow().broken.clone()
    }
}

impl State {
    /// Keeps the first reason.
    fn break_off(&mut self, reason: &str) {
        self.broken.get_or_insert_with(|| reason.to_owned());
        self.waiting.clear();
    }

    fn check(&self) -> io::Result<()> {
        match &self.broken {
            None => Ok(()),
            Some(reason) => Err(io::Error::other(format!("ww_can: {reason}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use super::*;

    /// What `settled` answers right now.
    fn settled(handed: &Handed) -> Poll<io::Result<()>> {
        pin!(handed.settled()).poll(&mut Context::from_waker(Waker::noop()))
    }

    fn is_settled(handed: &Handed) -> bool {
        matches!(settled(handed), Poll::Ready(Ok(())))
    }

    #[test]
    fn a_frame_is_settled_by_its_own_event() {
        // the numbers wrap
        let handed = Handed::starting_at(u32::MAX);
        assert!(is_settled(&handed), "nothing waits");
        let (first, second) = (handed.hand(), handed.hand());
        assert_ne!(first, second);
        handed.report(None, TxOutcome::Sent);
        handed.report(Some(TxMarker(UNib32(77))), TxOutcome::Sent);
        handed.report(second, TxOutcome::Sent);
        handed.report(second, TxOutcome::Sent);
        assert!(settled(&handed).is_pending(), "the first one still waits");
        assert_eq!(handed.take_back().expect("events come"), None);
        handed.report(first, TxOutcome::Sent);
        assert!(is_settled(&handed));
        let found = handed.take_back().expect("events come");
        assert_eq!(found, Some(TakeBack::Sent), "the abort came too late");
    }

    #[test]
    fn a_dropped_frame_is_not_settled_until_it_is_taken_back() {
        for outcome in [TxOutcome::Aborted, TxOutcome::Failed, TxOutcome::Rejected] {
            let handed = Handed::new();
            let (first, second) = (handed.hand(), handed.hand());
            handed.report(first, outcome);
            handed.report(second, TxOutcome::Sent);
            assert!(settled(&handed).is_pending(), "{outcome:?}");
            let found = handed.take_back().expect("events come");
            assert_eq!(found, Some(TakeBack::Dropped), "{outcome:?}");
            assert!(is_settled(&handed), "{outcome:?}");
        }
    }

    #[test]
    fn a_lost_event_is_never_taken_for_a_sent_frame() {
        let handed = Handed::new();
        handed.lost_events();
        assert!(is_settled(&handed), "it was about no frame of ours");
        let frame = handed.hand();
        handed.lost_events();
        handed.report(frame, TxOutcome::Sent);
        assert!(matches!(settled(&handed), Poll::Ready(Err(_))));
        handed.take_back().expect_err("the outcome is unknown");
        assert_eq!(handed.hand(), None, "frames go on without a marker");
    }

    #[test]
    fn a_device_that_reports_nothing_is_noticed() {
        let handed = Handed::new();
        for _ in 0..WAITING_MAX {
            assert!(handed.hand().is_some());
        }
        assert_eq!(handed.hand(), None);
        let reason = handed.broken().expect("it gave up");
        assert!(reason.contains("doesn't report"), "{reason}");
    }
}
