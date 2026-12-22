//! Between the HTTP tasks, which check who may open the WebSocket, and the API server, which has one client at a time.

use super::HTTP_SOCKETS;
use crate::http::KEY_LEN;
use core::cell::Cell;
use embassy_net::tcp::TcpSocket;
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_sync::channel::{Channel, TrySendError};
use embassy_sync::signal::Signal;

/// A checked WebSocket upgrade: the head was read, `101` is not sent yet.
pub(super) struct Upgrade {
    pub slot: usize,
    pub key: [u8; KEY_LEN],
    pub socket: TcpSocket<'static>,
}

/// The socket of an [`Upgrade`] on its way back to the HTTP task it came from.
pub(super) struct Returned {
    pub socket: TcpSocket<'static>,
    /// The API was served on it; otherwise another client was faster, and it is owed an answer.
    pub served: bool,
}

/// What the API's client is connected by.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Medium {
    WebSocket,
    Udp,
}

/// Joins the HTTP tasks and the API server of one interface. For one executor: all of them run on it.
pub struct Hub {
    /// The API server waits for a client.
    accepting: Cell<bool>,
    pub(super) active: Cell<Option<Medium>>,
    upgrades: Channel<NoopRawMutex, Upgrade, 1>,
    returned: [Signal<NoopRawMutex, Returned>; HTTP_SOCKETS],
}

impl Hub {
    pub const fn new() -> Self {
        Self {
            accepting: Cell::new(false),
            active: Cell::new(None),
            upgrades: Channel::new(),
            returned: [const { Signal::new() }; HTTP_SOCKETS],
        }
    }

    pub(super) fn is_accepting(&self) -> bool {
        self.accepting.get()
    }

    /// Hands an upgrade to the API server, or gives it back when that has a client.
    pub(super) fn offer(&self, upgrade: Upgrade) -> Result<(), Upgrade> {
        if !self.accepting.get() {
            return Err(upgrade);
        }
        self.upgrades
            .try_send(upgrade)
            .map_err(|TrySendError::Full(upgrade)| upgrade)
    }

    pub(super) async fn wait_returned(&self, slot: usize) -> Returned {
        match self.returned.get(slot) {
            Some(returned) => returned.wait().await,
            // an upgrade of a slot that isn't there is never handed over
            None => core::future::pending().await,
        }
    }

    /// The next client's upgrade. Cancelling it leaves the hub accepting and an offered upgrade in its place, for the
    /// next call: the server task starts this wait anew every time it wakes for something else.
    pub(super) async fn next_upgrade(&self) -> Upgrade {
        self.accepting.set(true);
        self.upgrades.receive().await
    }

    pub(super) fn give_back(&self, slot: usize, socket: TcpSocket<'static>, served: bool) {
        if let Some(returned) = self.returned.get(slot) {
            returned.signal(Returned { socket, served });
        }
    }

    /// A client is there: an upgrade that was offered too late goes back.
    pub(super) fn start(&self, medium: Medium) {
        self.active.set(Some(medium));
        self.accepting.set(false);
        if let Ok(late) = self.upgrades.try_receive() {
            self.give_back(late.slot, late.socket, false);
        }
    }
}

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}
