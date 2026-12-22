//! The WebSocket server's socket: its clients come from the HTTP tasks through the [`Hub`].

use super::SEND_TIMEOUT;
use super::api::ClientGone;
use super::hub::{Hub, Upgrade};
use super::quiet::Waiting;
use crate::http::{UPGRADE_HEAD_LEN, upgrade_head};
use cnt::cnt;
use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::Poll;
use embassy_net::tcp::State;
use embassy_time::with_timeout;
use ww_device::ws::Socket;

/// One client at a time. Its request head was read and checked by the HTTP task, so [`read`](Socket::read) starts
/// with a short one that has the client's key.
pub(super) struct UpgradeSocket {
    hub: &'static Hub,
    client: Option<Upgrade>,
    /// Bytes of the short head already read
    head_read: usize,
    /// Bytes waiting in the socket, and its state
    waiting: Waiting<(usize, State)>,
}

impl UpgradeSocket {
    pub fn new(hub: &'static Hub) -> Self {
        Self {
            hub,
            client: None,
            head_read: 0,
            waiting: Waiting::new(),
        }
    }
}

impl Socket for UpgradeSocket {
    type Error = ClientGone;

    async fn accept(&mut self) {
        if let Some(client) = self.client.take() {
            self.hub.give_back(client.slot, client.socket, true);
        }
        self.client = Some(self.hub.next_upgrade().await);
        self.head_read = 0;
        self.waiting.clear();
    }

    async fn read(&mut self, buf: &mut [u8]) -> Result<usize, ClientGone> {
        let client = self.client.as_mut().ok_or(ClientGone)?;
        if self.head_read < UPGRADE_HEAD_LEN {
            let head = upgrade_head(&client.key);
            let rest = head.get(self.head_read..).unwrap_or(&[]);
            let mut copied = 0;
            for (to, from) in buf.iter_mut().zip(rest) {
                *to = *from;
                copied += 1;
            }
            self.head_read += copied;
            return Ok(copied);
        }
        let (socket, waiting) = (&mut client.socket, &self.waiting);
        poll_fn(|cx| {
            let now = (socket.recv_queue(), socket.state());
            if waiting.is_quiet(cx.waker(), &now) {
                return Poll::Pending;
            }
            // holds nothing between polls
            let read = pin!(socket.read(buf)).poll(cx);
            if read.is_pending() {
                waiting.found_nothing(cx.waker(), now);
            } else {
                waiting.clear();
            }
            read
        })
        .await
        .map_err(|_reset| ClientGone)
    }

    async fn write(&mut self, bytes: &[u8]) -> Result<usize, ClientGone> {
        let client = self.client.as_mut().ok_or(ClientGone)?;
        if let Ok(written) = with_timeout(SEND_TIMEOUT, client.socket.write(bytes)).await {
            written.map_err(|_reset| ClientGone)
        } else {
            cnt!(ws_send_timeouts: u32, warn);
            Err(ClientGone)
        }
    }
}
