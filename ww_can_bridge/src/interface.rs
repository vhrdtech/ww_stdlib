//! [Bridge]: a channel of a `ww_can_bus` device as a [`CanInterface`].

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context as _, Result};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::task::AbortHandle;
use tracing::debug;
use wire_weaver::shrink_wrap::MaxLen;
use wire_weaver_client::can::{BusBitRates, CanFormat, CanFrame, CanInterface, RxQueue};
use wire_weaver_client::{
    CallError, ClientConfig, Commander, ConnectionEvent, DynClient, StreamEvent,
};
use ww_can_bus::{
    CanConfig, CanId, FilterConfigOwned, FrameKind, FrameOwned, NonMatching, RxFrameOwned,
    TxFrameOwned,
};
use ww_report::path::TraitAt;

use crate::{BridgeConfig, bus_config, channel};

/// Frames received from the device and not taken by the bus yet.
const RX_QUEUE_MAX: usize = 256;
/// Frames handed to the sending task and not written to the device yet: one at a time keeps send's waiting for
/// the device's queue.
const TX_QUEUE_MAX: usize = 1;

/// How long the bus waits for the reason the connection to its device ended, which comes right after the end. A
/// connection that doesn't reconnect ([`ClientConfig::hub_reconnect`] of `None`) says none.
const REASON_WAIT_MAX: Duration = Duration::from_secs(1);

/// Client of `ww_can_bus::Can` at an absolute path.
struct CanClient {
    cmd: Commander,
}

mod can_client {
    use super::*;
    wire_weaver::ww_codegen!(
        ww_can_bus::Can for CanClient,
        client = "trait_client",
        no_alloc = false,
        use_async = true,
    );
}

/// A frame for the sending task, and where its result goes.
type ToSend = (TxFrameOwned, oneshot::Sender<io::Result<()>>);

/// A channel of a `ww_can_bus` device, configured for the bus; see the [crate](crate) docs.
pub struct Bridge {
    cmd: Commander,
    received: Arc<RxQueue>,
    to_device: mpsc::Sender<ToSend>,
    /// The bit rates it was opened with
    rates: BusBitRates,
    /// The configuration in effect, which a bit-rate switch changes
    config: Mutex<(CanConfig, BridgeConfig)>,
    /// The channel's configuration before it was opened, restored on close
    saved: CanConfig,
    /// Filters were set: on close every frame is accepted again
    filtered: bool,
    tasks: [AbortHandle; 2],
    /// [`CanInterface::close`] restored the channel: drop leaves it
    closed: AtomicBool,
    /// Keeps the connection up
    _device: DynClient,
}

impl Bridge {
    /// Connects to the device `device` selects and configures its `channel` (the only one when `None`) for `rates`,
    /// for a bus that [`CanBus::attach`](wire_weaver_client::can::CanBus::attach) makes of it.
    ///
    /// # Errors
    ///
    /// The device is not found or doesn't serve `ww_can_bus::Can` (at that channel, on this crate's wire line), or
    /// the channel refuses the configuration.
    pub async fn open(
        device: ClientConfig,
        channel: Option<u32>,
        rates: BusBitRates,
        config: BridgeConfig,
    ) -> Result<Self> {
        // the connection future is large; boxed, it doesn't grow every future that opens a bridge
        let device = Box::pin(DynClient::from_config(device).connect())
            .await
            .context("connecting to the device")?;
        let at = channel::find(&device, channel)?;
        Self::start(device, &at, rates, config)
            .await
            .with_context(|| format!("configuring {}", at.name))
    }

    /// Configures the channel of `device` at `at` for `rates`, opens its frame stream and sink.
    async fn start(
        device: DynClient,
        at: &TraitAt,
        rates: BusBitRates,
        config: BridgeConfig,
    ) -> Result<Self> {
        let mut cmd = device.cmd().clone();
        cmd.set_base_path(at.path.clone());
        let client = CanClient { cmd: cmd.clone() };
        let saved = client
            .config()
            .call()
            .await
            .context("reading its configuration")?;
        let wanted = bus_config(rates, &config);
        client
            .configure(wanted.clone())
            .call()
            .await
            .map_err(|e| call_error(&e))
            .context("configuring it for the bus")?;
        let filtered = set_filters(&client, extended_only()).await?;
        let link = cmd.connection_events();
        let stream = client
            .rx()
            .call()
            .await
            .context("opening its frame stream")?;
        let sink = client.tx().await.context("opening its frame sink")?;

        let received = Arc::new(RxQueue::new("ww_can", RX_QUEUE_MAX));
        let (to_device, from_bus) = mpsc::channel(TX_QUEUE_MAX);
        let reader = tokio::spawn(read_frames(stream, link, received.clone()));
        let writer = tokio::spawn(write_frames(sink, from_bus));
        Ok(Self {
            cmd,
            received,
            to_device,
            rates,
            config: Mutex::new((wanted, config)),
            saved,
            filtered,
            tasks: [reader.abort_handle(), writer.abort_handle()],
            closed: AtomicBool::new(false),
            _device: device,
        })
    }

    fn client(&self) -> CanClient {
        CanClient {
            cmd: self.cmd.clone(),
        }
    }
}

/// Lets only 29-bit frames through: the bus link's frames, nothing of 11-bit protocols sharing the bus.
fn extended_only() -> FilterConfigOwned {
    FilterConfigOwned {
        filters: MaxLen::new_unchecked(Vec::new()),
        non_matching_standard: NonMatching::Reject,
        non_matching_extended: NonMatching::Accept {
            fifo: ww_can_bus::FifoIndex::new(0),
        },
        reject_remote: true,
    }
}

/// Every frame passes, as on a channel without filters.
fn accept_all() -> FilterConfigOwned {
    FilterConfigOwned {
        non_matching_standard: NonMatching::Accept {
            fifo: ww_can_bus::FifoIndex::new(0),
        },
        reject_remote: false,
        ..extended_only()
    }
}

/// Sets `filters`; `false` when the device has no filters, and the bus then ignores the frames it doesn't know.
async fn set_filters(client: &CanClient, filters: FilterConfigOwned) -> Result<bool> {
    match client.set_filters(filters).call().await {
        Ok(()) => Ok(true),
        Err(CallError::Common(common)) => {
            debug!("ww_can: no filters: {common}");
            Ok(false)
        }
        Err(CallError::Unimplemented { resource }) => {
            debug!("ww_can: no filters: the device has no {resource}");
            Ok(false)
        }
        Err(e) => Err(call_error(&e)).context("setting its filters"),
    }
}

/// A failed call with the device's own error.
fn call_error(e: &CallError<ww_can_bus::CanError>) -> anyhow::Error {
    anyhow::anyhow!("{e}")
}

/// Passes the device's frames to the bus until the stream ends.
async fn read_frames(
    mut stream: wire_weaver_client::PositionedStream<RxFrameOwned>,
    link: broadcast::Receiver<ConnectionEvent>,
    received: Arc<RxQueue>,
) {
    loop {
        match stream.recv_event().await {
            Ok(StreamEvent::Item { value, .. }) => {
                if let Some(frame) = from_device(&value.frame) {
                    received.push(frame).await;
                }
            }
            Ok(StreamEvent::Gap { .. }) => received.overflow(),
            Ok(StreamEvent::Disconnected) => {
                received.close(link_end(link).await);
                return;
            }
            Ok(StreamEvent::Closed) => {
                received.close("the device closed the frame stream".to_owned());
                return;
            }
            Ok(_) => {}
            Err(e) => {
                received.close(format!("the frame stream failed: {e}"));
                return;
            }
        }
    }
}

/// Why the connection to the device ended: a program on the bus reads it.
async fn link_end(mut link: broadcast::Receiver<ConnectionEvent>) -> String {
    let reason = async {
        loop {
            match link.recv().await {
                Ok(ConnectionEvent::Disconnected { reason, .. }) => return Some(reason),
                Err(broadcast::error::RecvError::Closed) => return None,
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
            }
        }
    };
    match tokio::time::timeout(REASON_WAIT_MAX, reason).await {
        Ok(Some(reason)) => reason.to_string(),
        Ok(None) | Err(_) => "the connection to the device ended".to_owned(),
    }
}

/// Writes the bus's frames to the device, one at a time, until the [Bridge] is dropped.
async fn write_frames(
    mut sink: wire_weaver_client::Sink<TxFrameOwned>,
    mut from_bus: mpsc::Receiver<ToSend>,
) {
    while let Some((frame, done)) = from_bus.recv().await {
        let result = sink.send_owned(frame).await.map_err(io::Error::other);
        let failed = result.is_err();
        // the bus stopped waiting: the frame is sent anyway
        _ = done.send(result);
        if failed {
            return;
        }
    }
}

/// The bus's frame, `None` for a remote frame: the bus link sends none.
fn from_device(frame: &FrameOwned) -> Option<CanFrame> {
    let (id, extended) = match frame.id {
        CanId::Standard(id) => (u32::from(id.value()), false),
        CanId::Extended(id) => (id.value(), true),
    };
    match frame.kind {
        FrameKind::Data | FrameKind::DataLongDlc { .. } => CanFrame::new(id, extended, &frame.data),
        FrameKind::Fd { brs, .. } => CanFrame::fd(id, extended, &frame.data, brs),
        FrameKind::Remote { .. } => None,
    }
}

/// The device's frame of the bus's `frame`.
fn to_device(frame: &CanFrame) -> io::Result<TxFrameOwned> {
    let id = if frame.extended {
        CanId::extended(frame.id)
    } else {
        u16::try_from(frame.id).ok().and_then(CanId::standard)
    };
    let id = id.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "an identifier of more bits than its kind",
        )
    })?;
    let kind = match frame.format() {
        CanFormat::Classic => FrameKind::Data,
        CanFormat::Fd { rate_switch } => FrameKind::Fd {
            brs: rate_switch,
            esi: false,
        },
    };
    Ok(TxFrameOwned {
        frame: FrameOwned {
            id,
            kind,
            data: MaxLen::new_unchecked(frame.data().to_vec()),
        },
        marker: None,
    })
}

impl CanInterface for Bridge {
    async fn send(&self, frame: &CanFrame) -> io::Result<()> {
        let frame = to_device(frame)?;
        let (done, result) = oneshot::channel();
        self.to_device
            .send((frame, done))
            .await
            .map_err(|_closed| self.received.closed_error())?;
        result
            .await
            .map_err(|_dropped| self.received.closed_error())?
    }

    async fn receive(&self) -> io::Result<CanFrame> {
        self.received.receive().await
    }

    fn take_rx_overflows(&self) -> u32 {
        self.received.take_overflows()
    }

    fn is_fd(&self) -> bool {
        self.rates.data.is_some()
    }

    fn bit_rates(&self) -> Option<BusBitRates> {
        Some(self.rates)
    }

    async fn set_bit_rates(&self, rates: BusBitRates) -> io::Result<()> {
        let wanted = {
            let config = self.config.lock().expect("not poisoned");
            bus_config(rates, &config.1)
        };
        self.client()
            .configure(wanted.clone())
            .call()
            .await
            .map_err(|e| io::Error::other(format!("switching the bit rates: {e}")))?;
        self.config.lock().expect("not poisoned").0 = wanted;
        Ok(())
    }

    /// Stops sending and receiving and restores the channel as it was before it was opened.
    async fn close(&self) -> io::Result<()> {
        for task in &self.tasks {
            task.abort();
        }
        self.closed.store(true, Ordering::Release);
        restore(self.client(), self.saved.clone(), self.filtered).await
    }
}

/// Restores the channel's configuration `saved`, and accepts every frame again if it was `filtered`.
///
/// # Errors
///
/// The first of the two calls that failed; the other runs all the same.
async fn restore(client: CanClient, saved: CanConfig, filtered: bool) -> io::Result<()> {
    let configured = client
        .configure(saved)
        .call()
        .await
        .map_err(|e| io::Error::other(format!("restoring the channel's configuration: {e}")));
    let opened = if filtered {
        client
            .set_filters(accept_all())
            .call()
            .await
            .map_err(|e| io::Error::other(format!("accepting every frame again: {e}")))
            .map(drop)
    } else {
        Ok(())
    };
    configured.map(drop).and(opened)
}

impl Drop for Bridge {
    /// Restores the channel in a task of the runtime, if it still runs and [`CanInterface::close`] did not: a program
    /// that ends right after never finishes it, so it awaits the close instead.
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
        if self.closed.load(Ordering::Acquire) {
            return;
        }
        let restoring = restore(self.client(), self.saved.clone(), self.filtered);
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                if let Err(e) = restoring.await {
                    debug!("ww_can: {e}");
                }
            });
        }
    }
}
