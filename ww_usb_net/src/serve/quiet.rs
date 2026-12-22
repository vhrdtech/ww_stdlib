//! Waiting on a socket without waking the IP stack.
//!
//! `embassy-net` runs its stack after every poll of a socket, also when nothing was there to read. The API server's
//! task waits for USB as well, so each packet over USB would run the stack for nothing, which took 17 % off the
//! throughput of USB.

use core::cell::RefCell;
use core::task::Waker;

/// Who the socket wakes when `S`, all that a read of it depends on, is another than it was. Nothing needs to be asked
/// of the socket until then.
pub(super) struct Waiting<S>(RefCell<Option<(Waker, S)>>);

impl<S: PartialEq> Waiting<S> {
    pub const fn new() -> Self {
        Self(RefCell::new(None))
    }

    /// A read has nothing to find: `waker` is registered since one found nothing, and the socket is as it was.
    pub fn is_quiet(&self, waker: &Waker, socket: &S) -> bool {
        let waiting = self.0.borrow();
        waiting
            .as_ref()
            .is_some_and(|(registered, was)| was == socket && registered.will_wake(waker))
    }

    /// A read found nothing and registered `waker`.
    pub fn found_nothing(&self, waker: &Waker, socket: S) {
        self.0.replace(Some((waker.clone(), socket)));
    }

    /// A read found something, or it is another socket.
    pub fn clear(&self) {
        self.0.replace(None);
    }
}
