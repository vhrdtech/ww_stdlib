//! Port 80: the start page, and the WebSocket upgrades that are handed to the API server.
//!
//! Who gets what is decided in [`crate::http`].

use super::hub::{Hub, Upgrade};
use crate::HTTP_PORT;
use crate::http::{Action, Head, Refusal, Request};
use crate::page::{HEADERS, Page};
use cnt::cnt;
use embassy_net::tcp::{Error, TcpSocket};
use embassy_time::{Duration, Timer, with_timeout};

/// For the whole request head: a connection that sends nothing (browsers open spare ones) must not hold a socket.
const HEAD_TIMEOUT: Duration = Duration::from_secs(2);
/// For the whole response.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
/// For the other end to close too.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(1);
/// TCP gives up on a peer that acknowledges nothing for this long; keep-alives ask it when nothing else does.
const PEER_TIMEOUT: Duration = Duration::from_secs(10);
const KEEP_ALIVE: Duration = Duration::from_secs(3);
/// An upgrade waits this long for the client before it to be let go: a page that is reloaded closes its WebSocket
/// only moments before it opens the next.
const TURN_TIMEOUT: Duration = Duration::from_millis(500);
const TURN_POLL: Duration = Duration::from_millis(20);

/// Serves port 80 on one socket, for good.
///
/// `slot` is the socket's number in [`Sockets::http`](super::Sockets::http), `device` the unit's own address.
pub async fn http(
    slot: usize,
    mut socket: TcpSocket<'static>,
    hub: &'static Hub,
    device: [u8; 4],
    page: &'static Page,
) -> ! {
    // a frame goes out when the API server says so
    socket.set_nagle_enabled(false);
    loop {
        if socket.accept(HTTP_PORT).await.is_err() {
            cnt!(http_accept_errors: u32, warn);
            socket.abort();
            Timer::after(TURN_POLL).await;
            continue;
        }
        socket.set_timeout(Some(PEER_TIMEOUT));
        socket.set_keep_alive(Some(KEEP_ALIVE));
        socket = serve(slot, socket, hub, device, page).await;
        close(&mut socket).await;
    }
}

/// One request. Gives the socket back when the connection is done with.
async fn serve(
    slot: usize,
    mut socket: TcpSocket<'static>,
    hub: &'static Hub,
    device: [u8; 4],
    page: &'static Page,
) -> TcpSocket<'static> {
    let Ok(Ok(request)) = with_timeout(HEAD_TIMEOUT, read_head(&mut socket)).await else {
        cnt!(http_no_request: u32);
        return socket;
    };
    let refusal = match request.and_then(|request| request.decide(device)) {
        Ok(Action::Page { head_only }) => {
            let body = (!head_only).then(|| page.parts());
            let parts = core::iter::once(HEADERS).chain(body.into_iter().flatten());
            respond(&mut socket, parts.map(str::as_bytes)).await;
            return socket;
        }
        Ok(Action::Upgrade { key }) => match upgrade(Upgrade { slot, key, socket }, hub).await {
            Ok(served) => return served,
            Err(refused) => {
                socket = refused;
                Refusal::Busy
            }
        },
        Err(refusal) => refusal,
    };
    cnt!(http_refused: u32, info);
    respond(&mut socket, [refusal.response()]).await;
    socket
}

/// Lends the socket to the API server until its client is gone. `Err`: it serves another client.
async fn upgrade(
    upgrade: Upgrade,
    hub: &'static Hub,
) -> Result<TcpSocket<'static>, TcpSocket<'static>> {
    let slot = upgrade.slot;
    // the time out leaves the answer to `offer`
    _ = with_timeout(TURN_TIMEOUT, async {
        while !hub.is_accepting() {
            Timer::after(TURN_POLL).await;
        }
    })
    .await;
    hub.offer(upgrade).map_err(|refused| refused.socket)?;
    let returned = hub.wait_returned(slot).await;
    if returned.served {
        Ok(returned.socket)
    } else {
        Err(returned.socket)
    }
}

/// Reads up to the end of the head; bytes after it stay in the socket.
async fn read_head(socket: &mut TcpSocket<'static>) -> Result<Result<Request, Refusal>, Error> {
    let mut head = Head::new();
    loop {
        let fed = socket
            .read_with(|bytes| match head.feed(bytes) {
                Ok((taken, request)) => (taken, Ok(request)),
                Err(refusal) => (bytes.len(), Err(refusal)),
            })
            .await?;
        match fed {
            Ok(None) => {}
            Ok(Some(request)) => return Ok(Ok(request)),
            Err(refusal) => return Ok(Err(refusal)),
        }
    }
}

async fn respond(socket: &mut TcpSocket<'static>, parts: impl IntoIterator<Item = &'static [u8]>) {
    let write = async {
        for mut rest in parts {
            while !rest.is_empty() {
                let written = socket.write(rest).await?;
                rest = rest.get(written..).unwrap_or(&[]);
            }
        }
        Ok::<(), Error>(())
    };
    if !matches!(with_timeout(RESPONSE_TIMEOUT, write).await, Ok(Ok(()))) {
        cnt!(http_send_errors: u32);
    }
}

/// Ends the connection: what was written still goes out. The other end closes too, or is reset: a reset right away
/// would make some systems drop what they have not handed to the browser yet.
async fn close(socket: &mut TcpSocket<'static>) {
    socket.close();
    _ = with_timeout(CLOSE_TIMEOUT, async {
        _ = socket.flush().await;
        let mut rest = [0u8; 32];
        while matches!(socket.read(&mut rest).await, Ok(n) if n > 0) {}
    })
    .await;
    socket.abort();
    // the reset goes out before the socket listens again
    _ = with_timeout(CLOSE_TIMEOUT, socket.flush()).await;
}
