//! A simulated bridge board: `ww_can_bus::Can` channels in an array, served over the in-process medium.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use tokio::sync::{Notify, mpsc, watch};
use tokio::task::JoinHandle;
use wire_weaver::prelude::*;
use wire_weaver::{EventOut, RpcResult, ValidIndices};
use wire_weaver_client::in_process::{self, TokioClock};
use ww_can_bus::{
    CanConfig, CanError, CanId, Capabilities, ErrorState, FilterConfig, FilterConfigOwned,
    FrameKind, NonMatching, Status, Timing, TimingLimits, TxEvent, TxFrame, TxMarker, TxOutcome,
};
use ww_can_sim::{Frame, Id, Node};
use ww_client_server::ResourceIndex;
use ww_device::LinkConfig;
use ww_si::prefix::One;
use ww_si::ww_numeric::NumericValue;
use ww_si::{Fixed, Hertz, units};
use ww_stream::sink::SinkCredit;
use ww_stream::tx::Counted;

/// The longest message between the host and the board.
const MESSAGE_MAX: usize = 1024;
/// Bytes of frames the board's sink takes before the host waits.
const TX_CREDIT: u32 = 512;
/// Frames and TX events the board's nodes passed on and the server didn't take yet.
const RECEIVED_MAX: usize = 64;

/// Whether a board built with the B135B's number types only (`u8`, `u16`, `u32`, `uvlq32`, `f32`) reads the
/// quantities of `config`. Every number type is built in here, so the board refuses what the B135B could not decode.
fn board_reads(config: &CanConfig) -> bool {
    let reads = |value: &NumericValue| {
        matches!(
            value,
            NumericValue::U8(_)
                | NumericValue::U16(_)
                | NumericValue::U32(_)
                | NumericValue::UVlq32(_)
                | NumericValue::F32(_)
        )
    };
    let rate = |timing: &Timing| match timing {
        Timing::Rate { rate, .. } => reads(&rate.value),
        Timing::Segments(_) | Timing::Unknown(_) => true,
    };
    rate(&config.nominal)
        && config.fd.as_ref().is_none_or(|fd| rate(&fd.data))
        && config
            .bus_off_recovery
            .is_none_or(|after| reads(&after.value))
}

/// The highest nominal bit rate of the board's channels: that of CAN.
pub const BOARD_RATE_MAX: u32 = 1_000_000;

/// Whether the board's channels can run at the nominal bit rate of `config`.
fn board_reaches(config: &CanConfig) -> bool {
    match &config.nominal {
        Timing::Rate { rate, .. } => {
            !matches!(rate.value, NumericValue::U32(rate) if rate > BOARD_RATE_MAX)
        }
        Timing::Segments(_) | Timing::Unknown(_) => true,
    }
}

/// What the tests see of a channel.
#[derive(Clone, Debug)]
pub struct ChannelState {
    /// The configuration in effect
    pub config: CanConfig,
    /// The filters set, `None` before any
    pub filters: Option<FilterConfigOwned>,
    /// Frames the host sent on the channel
    pub sent: usize,
}

/// The optional items the board serves.
#[derive(Copy, Clone, Debug)]
pub struct Optional {
    pub filters: bool,
    pub tx_events: bool,
    pub tx_abort: bool,
}

/// What happens to the TX events of the board.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Events {
    /// The host gets them
    Told,
    /// They come once this changes
    Held,
    /// They are lost, and the next one tells so
    Lost,
}

/// A board running on the test's `LocalSet`.
pub struct Board {
    /// Its channels, as the tests see them: `subscribe()` waits for a change
    pub channels: watch::Sender<Vec<ChannelState>>,
    held: watch::Sender<bool>,
    /// What happens to its TX events
    pub events: watch::Sender<Events>,
    task: JoinHandle<()>,
}

impl Board {
    /// Serves `nodes.len()` channels at the in-process `path`, channel `i` on `nodes[i]` (none: a channel to no bus),
    /// each configured with `config` to start with. Its introspection data goes into the test resolver's cache.
    /// It serves every item of `optional`.
    pub fn start(
        path: &str,
        nodes: Vec<Option<Node>>,
        config: &CanConfig,
        optional: Optional,
    ) -> Self {
        let state = ChannelState {
            config: config.clone(),
            filters: None,
            sent: 0,
        };
        // what a host would download from the board, put where the test resolver finds it
        tests_common::api!(api_impl).seed();
        let channels = watch::Sender::new(vec![state; nodes.len()]);
        let (held, hold) = watch::channel(false);
        let (received_tx, received) = mpsc::channel(RECEIVED_MAX);
        let (events, events_now) = watch::channel(Events::Told);
        let queues: Vec<Rc<TxQueue>> = nodes.iter().map(|_| Rc::default()).collect();
        for (i, node) in nodes.iter().enumerate() {
            if let Some(node) = node {
                tokio::task::spawn_local(pass_on(
                    i,
                    node.clone(),
                    hold.clone(),
                    received_tx.clone(),
                ));
                tokio::task::spawn_local(send_queued(
                    i,
                    node.clone(),
                    queues[i].clone(),
                    events_now.clone(),
                    received_tx.clone(),
                ));
            }
        }
        let server = Server {
            channels: channels.clone(),
            rx: nodes.iter().map(|_| Counted::new()).collect(),
            tx: nodes.iter().map(|_| SinkCredit::new(TX_CREDIT)).collect(),
            tx_events: nodes.iter().map(|_| Counted::new()).collect(),
            nodes,
            queues,
            passed_on: received_tx,
            optional,
            stream_sessions: 0,
        };
        let task = tokio::task::spawn_local(serve(
            in_process::device(path, MESSAGE_MAX),
            server,
            received,
        ));
        Self {
            channels,
            held,
            events,
            task,
        }
    }

    /// Stops passing frames on while `held`: the nodes' receive FIFOs fill and then lose frames.
    pub fn hold(&self, held: bool) {
        self.held.send_replace(held);
    }

    /// Unplugs the board.
    pub fn unplug(self) {
        self.task.abort();
    }
}

/// What a node passes on to the server.
enum Received {
    Frame(usize, Frame),
    /// Frames the node's receive FIFO lost
    Lost(usize, u64),
    /// What became of a sent frame
    Outcome(usize, TxEvent),
    /// The same, but the event is lost
    OutcomeLost(usize),
}

/// A frame of the host in the board's queue.
struct Queued {
    frame: Frame,
    id: CanId,
    marker: Option<TxMarker>,
}

impl Queued {
    fn event(&self, outcome: TxOutcome) -> TxEvent {
        TxEvent {
            marker: self.marker,
            id: self.id,
            outcome,
            queued: None,
        }
    }
}

/// The frames of a channel that its controller doesn't have yet.
#[derive(Default)]
struct TxQueue {
    frames: RefCell<VecDeque<Queued>>,
    added: Notify,
}

/// Sends channel `i`'s frames on `node`, one at a time, and tells what became of each.
async fn send_queued(
    i: usize,
    node: Node,
    queue: Rc<TxQueue>,
    mut events: watch::Receiver<Events>,
    to: mpsc::Sender<Received>,
) {
    loop {
        let next = queue.frames.borrow_mut().pop_front();
        let Some(next) = next else {
            queue.added.notified().await;
            continue;
        };
        let sent = node.stats().sent;
        let outcome = match node.send(next.frame).await {
            Err(_not_sendable) => TxOutcome::Rejected,
            Ok(()) => {
                node.flush().await;
                if node.stats().sent > sent {
                    TxOutcome::Sent
                } else {
                    TxOutcome::Aborted
                }
            }
        };
        let is_lost = match events.wait_for(|events| *events != Events::Held).await {
            Ok(events) => *events == Events::Lost,
            Err(_board_gone) => return,
        };
        let told = if is_lost {
            Received::OutcomeLost(i)
        } else {
            Received::Outcome(i, next.event(outcome))
        };
        if to.send(told).await.is_err() {
            return;
        }
    }
}

/// Passes channel `i`'s frames from `node` on, while not held.
async fn pass_on(
    i: usize,
    node: Node,
    mut hold: watch::Receiver<bool>,
    to: mpsc::Sender<Received>,
) {
    let mut lost = 0;
    loop {
        if hold.wait_for(|held| !held).await.is_err() {
            return;
        }
        // a hold also stops a read already waiting; `recv` is cancel-safe
        let frame = tokio::select! {
            biased;
            _ = hold.wait_for(|held| *held) => continue,
            received = node.recv() => received.frame,
        };
        let now_lost = node.stats().rx_lost;
        if now_lost > lost {
            if to.send(Received::Lost(i, now_lost - lost)).await.is_err() {
                return;
            }
            lost = now_lost;
        }
        if to.send(Received::Frame(i, frame)).await.is_err() {
            return;
        }
    }
}

async fn serve(
    medium: (in_process::DeviceTx, in_process::DeviceRx),
    mut board: Server,
    mut received: mpsc::Receiver<Received>,
) {
    let (mut scratch, mut event_scratch) = ([0; MESSAGE_MAX], [0; MESSAGE_MAX]);
    let config = LinkConfig::new(
        can_bridge_api::CAN_ADAPTER_FULL_GID,
        can_bridge_api::CAN_ADAPTER_WIRE_VERSION,
        api_impl::api_hash(),
        api_impl::image_facts(),
        ww_client_server::COMPACT_VERSION,
    );
    let mut server = ww_device::Server::new(
        config,
        medium.0,
        medium.1,
        TokioClock::new(),
        &mut scratch,
        &mut event_scratch,
    );
    loop {
        tokio::select! {
            biased;
            ready = server.wait() => {
                _ = server.handle(ready, &mut board).await;
            }
            Some(event) = received.recv() => {
                board.pass_on(event, &mut server.sink()).await;
            }
        }
    }
}

/// The board's server.
struct Server {
    channels: watch::Sender<Vec<ChannelState>>,
    nodes: Vec<Option<Node>>,
    rx: Vec<Counted>,
    tx: Vec<SinkCredit>,
    tx_events: Vec<Counted>,
    queues: Vec<Rc<TxQueue>>,
    passed_on: mpsc::Sender<Received>,
    optional: Optional,
    stream_sessions: u32,
}

impl Server {
    /// Sends a TX event to the host, or a received frame when the channel's filters let it through.
    async fn pass_on(&mut self, received: Received, out: &mut impl EventOut) {
        let (i, frame) = match received {
            Received::Frame(i, frame) => (i, frame),
            Received::Lost(i, units) => {
                self.rx[i].lost(units);
                return;
            }
            Received::OutcomeLost(i) => {
                self.tx_events[i].lost(1);
                return;
            }
            Received::Outcome(i, event) => {
                let index = u32::try_from(i).expect("a few channels");
                _ = api_impl::stream_data_ser()
                    .can(index)
                    .tx_events_send(&mut self.tx_events[i], &event, 1, None, out)
                    .await;
                return;
            }
        };
        let id = frame.id();
        let accepted = match &self.channels.borrow()[i].filters {
            None => true,
            // the bridge sets no filter elements: only what non-matching frames do counts
            Some(filters) if id.is_extended() => {
                matches!(filters.non_matching_extended, NonMatching::Accept { .. })
            }
            Some(filters) => matches!(filters.non_matching_standard, NonMatching::Accept { .. }),
        };
        if !accepted {
            return;
        }
        let can_id = if id.is_extended() {
            CanId::extended(id.raw())
        } else {
            u16::try_from(id.raw()).ok().and_then(CanId::standard)
        };
        let kind = match frame.format() {
            ww_can_sim::Format::Classic => FrameKind::Data,
            ww_can_sim::Format::Fd { rate_switch } => FrameKind::Fd {
                brs: rate_switch,
                esi: false,
            },
        };
        let value = ww_can_bus::RxFrame {
            frame: ww_can_bus::Frame {
                id: can_id.expect("the bus's identifiers fit"),
                kind,
                data: MaxLen::new_unchecked(RefVec::new_bytes(frame.data())),
            },
            filter: None,
        };
        let index = u32::try_from(i).expect("a few channels");
        _ = api_impl::stream_data_ser()
            .can(index)
            .rx_send(&mut self.rx[i], &value, 1, None, out)
            .await;
    }
}

/// The index of the channel an item of `can[]` is called on.
fn channel(index_chain: [ResourceIndex; 1]) -> usize {
    usize::try_from(index_chain[0].get().0).expect("a few channels")
}

/// Classic CAN and CAN FD, no filter elements: only what happens to non-matching frames.
fn capabilities() -> Capabilities<'static> {
    let limits = TimingLimits {
        prescaler_min: Fixed::new(1),
        prescaler_max: Fixed::new(512),
        seg1_min: Fixed::new(2),
        seg1_max: Fixed::new(256),
        seg2_min: Fixed::new(1),
        seg2_max: Fixed::new(128),
        sjw_max: Fixed::new(128),
    };
    Capabilities {
        clock: Hertz::mega(80u8),
        nominal: limits,
        data: Some(limits),
        tdc: true,
        restricted: false,
        listen_only: false,
        internal_loopback: false,
        external_loopback: false,
        test_mode: false,
        sleep: false,
        one_shot: false,
        presume_ack: false,
        triple_sample: false,
        tx_pause: false,
        tx_order: false,
        rx_overflow: false,
        edge_filtering: false,
        protocol_exception: false,
        wake_on_bus: false,
        long_dlc: false,
        auto_recovery: true,
        timestamps: None,
        rx_fifos: Fixed::new(1),
        rx_fifo_depth: Fixed::new(64),
        tx_queue_depth: Fixed::new(32),
        tx_buffers: Fixed::new(0),
        rx_buffers: Fixed::new(0),
        standard_filters: Fixed::new(0),
        extended_filters: Fixed::new(0),
        filter_mask: false,
        filter_range: false,
        memory: None,
        transceiver_modes: ww_can_bus::TransceiverModes {
            standby: false,
            silent: false,
            sleep: false,
        },
        termination: MaxLen::new_unchecked(RefVec::Slice { slice: &[] }),
        performance: None,
    }
}

/// The handlers of `ww_can_bus::Can`: `can_` and the item's name.
#[expect(
    clippy::unused_async,
    reason = "the generated dispatch awaits every handler"
)]
#[expect(
    clippy::unused_async_trait_impl,
    reason = "the generated dispatch awaits every handler"
)]
impl Server {
    fn valid_indices_root_can(&mut self) -> ValidIndices<'_> {
        ValidIndices::range_u32(0..u32::try_from(self.nodes.len()).expect("a few channels"))
    }

    fn new_stream_session(&mut self) -> u32 {
        self.stream_sessions = self.stream_sessions.wrapping_add(1);
        self.stream_sessions
    }

    async fn can_capabilities(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        _index_chain: [ResourceIndex; 1],
    ) -> RpcResult<Capabilities<'_>> {
        RpcResult::Ready(capabilities())
    }

    async fn can_configure(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        index_chain: [ResourceIndex; 1],
        config: CanConfig,
    ) -> RpcResult<Result<CanConfig, wire_weaver::Error<'_, CanError>>> {
        if !board_reads(&config) || !board_reaches(&config) {
            return RpcResult::Ready(Err(wire_weaver::CommonError::Unsupported.into()));
        }
        let i = channel(index_chain);
        self.channels
            .send_modify(|channels| channels[i].config = config.clone());
        RpcResult::Ready(Ok(config))
    }

    async fn can_config(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        index_chain: [ResourceIndex; 1],
    ) -> RpcResult<CanConfig> {
        RpcResult::Ready(self.channels.borrow()[channel(index_chain)].config.clone())
    }

    async fn get_can_status(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        _index_chain: [ResourceIndex; 1],
    ) -> GetResult<Status, CommonError<'_>> {
        GetResult::Value(Status {
            state: ErrorState::Active,
            tec: 0,
            rec: 0,
            last_error: None,
            last_data_error: None,
        })
    }

    async fn can_set_filters(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        index_chain: [ResourceIndex; 1],
        filters: FilterConfig<'_>,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, CanError>>> {
        if !self.optional.filters {
            return RpcResult::Unimplemented;
        }
        let owned = FilterConfigOwned {
            filters: MaxLen::new_unchecked(
                filters
                    .filters
                    .iter()
                    .map(|f| f.expect("a filter"))
                    .collect(),
            ),
            non_matching_standard: filters.non_matching_standard,
            non_matching_extended: filters.non_matching_extended,
            reject_remote: filters.reject_remote,
        };
        let i = channel(index_chain);
        self.channels
            .send_modify(|channels| channels[i].filters = Some(owned));
        RpcResult::Ready(Ok(()))
    }

    async fn can_rx(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        _index_chain: [ResourceIndex; 1],
    ) -> RpcResult<()> {
        RpcResult::Ready(())
    }

    async fn close_can_rx(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        _index_chain: [ResourceIndex; 1],
    ) {
    }

    async fn stream_can_rx(&mut self, index_chain: [ResourceIndex; 1]) -> &mut Counted {
        &mut self.rx[channel(index_chain)]
    }

    async fn can_tx_events(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        _index_chain: [ResourceIndex; 1],
    ) -> RpcResult<()> {
        if self.optional.tx_events {
            RpcResult::Ready(())
        } else {
            RpcResult::Unimplemented
        }
    }

    async fn close_can_tx_events(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        _index_chain: [ResourceIndex; 1],
    ) {
    }

    async fn stream_can_tx_events(&mut self, index_chain: [ResourceIndex; 1]) -> &mut Counted {
        &mut self.tx_events[channel(index_chain)]
    }

    async fn can_tx_abort(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        index_chain: [ResourceIndex; 1],
    ) -> RpcResult<Fixed<units::Frame, One, u32>> {
        if !self.optional.tx_abort {
            return RpcResult::Unimplemented;
        }
        let i = channel(index_chain);
        let queued = std::mem::take(&mut *self.queues[i].frames.borrow_mut());
        for frame in &queued {
            let event = Received::Outcome(i, frame.event(TxOutcome::Aborted));
            self.passed_on.try_send(event).expect("room for the events");
        }
        // the one in the controller gets its event from `send_queued`
        let in_controller = self.nodes[i].as_ref().map_or(0, Node::abort_pending);
        let dropped = u32::try_from(queued.len() + in_controller).expect("a few frames");
        RpcResult::Ready(Fixed::new(dropped))
    }

    fn credit_can_tx(&mut self, index_chain: [ResourceIndex; 1]) -> &mut SinkCredit {
        &mut self.tx[channel(index_chain)]
    }

    async fn sideband_can_tx(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        _index_chain: [ResourceIndex; 1],
        _sideband: ww_client_server::StreamSideband,
    ) -> Option<ww_client_server::StreamSideband> {
        None
    }

    async fn write_can_tx(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        index_chain: [ResourceIndex; 1],
        value: TxFrame<'_>,
    ) {
        let i = channel(index_chain);
        self.channels.send_modify(|channels| channels[i].sent += 1);
        let frame = &value.frame;
        let id = match frame.id {
            CanId::Standard(id) => Id::standard(id.value()),
            CanId::Extended(id) => Id::extended(id.value()),
        }
        .expect("the bus's identifiers fit");
        let data = frame.data.as_slice();
        let frame = match frame.kind {
            FrameKind::Fd { brs, .. } => Frame::fd(id, data, brs),
            _ => Frame::classic(id, data),
        }
        .expect("a frame the bus takes");
        if self.nodes[i].is_some() {
            // a frame no node acknowledges stays queued: the host's link times out
            self.queues[i].frames.borrow_mut().push_back(Queued {
                frame,
                id: value.frame.id,
                marker: value.marker,
            });
            self.queues[i].added.notify_one();
        }
        let len = self.tx[i].last_item_len();
        self.tx[i].free(len);
    }
}

impl wire_weaver::WireWeaverAsyncApiBackend for Server {
    type Medium = ();
    type Lock = wire_weaver::CriticalSectionRawMutex;

    async fn process_bytes<'a>(
        &mut self,
        origin: &wire_weaver::CallContext,
        out: &mut wire_weaver::EventQueue<'_, Self::Lock>,
        medium: (),
        data: &[u8],
        scratch: &'a mut [u8],
    ) -> Result<&'a [u8], ShrinkWrapError> {
        self.process_request_from(origin, data, scratch, out, medium)
            .await
    }

    fn version(&self) -> wire_weaver::ww_version::FullVersion<'_> {
        can_bridge_api::CAN_ADAPTER_FULL_GID
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "the generated process_shared_bytes and process_shared_from answer at once; the backend trait awaits them"
)]
mod api_impl {
    wire_weaver::ww_codegen!(
        can_bridge_api :: CanAdapter for super::Server,
        server = true, no_alloc = true, use_async = true,
        method_model = "_=immediate",
        property_model = "_=get_set",
        omit = [
            "can.set_mode", "can.recover", "can.bus_errors",
            "can.protocol_status", "can.bus_load", "can.detect_timing", "can.set_layout",
            "can.rx_buffers", "can.tx_buffers", "can.transceiver", "can.terminator", "can.test_pins"
        ],
    );
}
