//! Flash and static memory that `ww_lifecycle` and `ww_lifecycle_device` add to a server behind its link with one level
//! that programs arm (STD-149): `just lifecycle-size`. Built only, never run: the packet, the clock and the flash are
//! opaque, so nothing of the server is dropped.
#![no_main]
#![no_std]

use core::hint::black_box;
use core::pin::pin;
use core::task::{Context as TaskContext, Poll, Waker};

// the critical section of Cortex-M0+
use cortex_m as _;
use cortex_m_rt::entry;
#[cfg(any(feature = "lifecycle-choices", feature = "lifecycle-device"))]
use embedded_storage_async::nor_flash::{ErrorType, NorFlash, ReadNorFlash};
use static_cell::ConstStaticCell;
use wire_weaver::WireWeaverAsyncApiBackend;
use wire_weaver::lifecycle::{Gate, Levels};
use wire_weaver::prelude::*;
use wire_weaver::shrink_wrap::Error as ShrinkWrapError;
use ww_device::arming::Arms;
use ww_device::{Clock, Instant, LinkConfig, MessageRx, MessageTx, Server};
#[cfg(any(feature = "lifecycle-choices", feature = "lifecycle-device"))]
use ww_settings::Store;

#[cfg(feature = "lifecycle-shown")]
use ww_lifecycle::LastAction;
#[cfg(feature = "lifecycle-holds")]
use ww_lifecycle::OpenHold;
#[cfg(feature = "lifecycle-choices")]
use ww_lifecycle::{ChoiceError, HoldTime, LevelChoices, PathId, WithoutHost};

const MESSAGE_LEN_MAX: usize = 256;

/// The settings a device has anyway.
#[cfg(feature = "lifecycle-device")]
type OwnSettings = ww_settings::Settings<own::Own, 32>;

#[cfg(feature = "lifecycle-device")]
mod own {
    #[derive(ww_settings::Settings, Clone, Debug, PartialEq)]
    pub struct Own {
        #[setting(slot = 0, default = 100)]
        pub level: u16,
    }
}

static ARMS: Arms<{ api_impl::PLACES }> = Arms::new(&api_impl::ARMING);

/// What shows the armed levels: with the choices it also stores them.
#[cfg(feature = "lifecycle-choices")]
type Held = ww_lifecycle_device::ArmedLevels<{ api_impl::PLACES }>;
#[cfg(all(feature = "lifecycle-shown", not(feature = "lifecycle-choices")))]
type Held = ww_lifecycle_device::ShownArms<{ api_impl::PLACES }>;

#[cfg(feature = "lifecycle-choices")]
fn new_held() -> Held {
    Held::new(&ARMS, ww_settings::Key(2))
}

#[cfg(all(feature = "lifecycle-shown", not(feature = "lifecycle-choices")))]
const fn new_held() -> Held {
    Held::new(&ARMS)
}

/// The output; its pin is opaque.
struct Board {
    #[cfg(any(feature = "lifecycle-choices", feature = "lifecycle-device"))]
    store: Store<OpaqueFlash, 256>,
    #[cfg(any(feature = "lifecycle-shown", feature = "lifecycle-device"))]
    observe: api_impl::ObserveState,
    #[cfg(feature = "lifecycle-shown")]
    held: Held,
    #[cfg(feature = "lifecycle-device")]
    own: OwnSettings,
}

impl Board {
    fn new() -> Self {
        Board {
            #[cfg(any(feature = "lifecycle-choices", feature = "lifecycle-device"))]
            store: Store::new(OpaqueFlash, 0..4096).expect("two pages"),
            #[cfg(any(feature = "lifecycle-shown", feature = "lifecycle-device"))]
            observe: api_impl::ObserveState::new(Default::default()),
            #[cfg(feature = "lifecycle-shown")]
            held: new_held(),
            #[cfg(feature = "lifecycle-device")]
            own: OwnSettings::new(ww_settings::Key(1), Default::default()),
        }
    }

    fn lifecycle_gate(&self) -> &Gate {
        ARMS.gate()
    }

    fn set_motor_enabled(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        value: bool,
    ) -> SetResult<CommonError<'_>> {
        black_box(value);
        Set
    }

    fn get_motor_enabled(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
    ) -> GetResult<bool, CommonError<'_>> {
        Value(black_box(false))
    }
}

#[cfg(any(feature = "lifecycle-shown", feature = "lifecycle-device"))]
impl Board {
    fn observe_state(&mut self) -> &mut api_impl::ObserveState {
        &mut self.observe
    }
}

#[cfg(feature = "lifecycle-device")]
impl Board {
    fn get_output(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
    ) -> GetResult<lifecycle_api::Voltage, CommonError<'_>> {
        Value(black_box(lifecycle_api::Voltage::bounded(0)))
    }
}

#[cfg(feature = "lifecycle-shown")]
impl Board {
    fn get_lifecycle_last_action(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
    ) -> GetResult<LastAction<'_>, CommonError<'_>> {
        self.held.last_action(OpaqueClock.now())
    }

    #[cfg(feature = "lifecycle-holds")]
    fn get_lifecycle_open_holds(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
    ) -> GetResult<RefVec<'_, OpenHold<'_>>, CommonError<'_>> {
        self.held.open_holds(OpaqueClock.now())
    }
}

#[cfg(feature = "lifecycle-choices")]
impl Board {
    fn get_lifecycle_levels(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
    ) -> GetResult<LevelChoices<'_>, CommonError<'_>> {
        self.held.levels()
    }

    async fn lifecycle_set_level(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        level: RefVec<'_, PathId>,
        time: Option<HoldTime>,
        without_host: WithoutHost,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, ChoiceError>>> {
        let set = self
            .held
            .set_level(&mut self.store, &level, time, without_host);
        Ready(set.await)
    }

    async fn lifecycle_reset_levels(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
    ) -> RpcResult<Result<(), CommonError<'_>>> {
        Ready(self.held.reset_levels(&mut self.store).await)
    }

    async fn lifecycle_set_time(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        level: RefVec<'_, PathId>,
        time: Option<HoldTime>,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, ChoiceError>>> {
        Ready(self.held.set_time(&mut self.store, &level, time).await)
    }

    async fn lifecycle_stop_without_host(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        level: RefVec<'_, PathId>,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, ChoiceError>>> {
        Ready(self.held.stop_without_host(&mut self.store, &level).await)
    }

    async fn lifecycle_keep_going_without_host(
        &mut self,
        _cx: &mut Context<'_, impl EventOut>,
        level: RefVec<'_, PathId>,
    ) -> RpcResult<Result<(), wire_weaver::Error<'_, ChoiceError>>> {
        let set = self.held.keep_going_without_host(&mut self.store, &level);
        Ready(set.await)
    }
}

macro_rules! server {
    ($root:ident, $handlers:literal, [$($omit:tt),*]) => {
        wire_weaver::ww_codegen!(
            lifecycle_api :: $root for super::Board,
            server = true, no_alloc = true, use_async = true,
            handler_model = $handlers,
            method_model = "_=immediate",
            property_model = "_=get_set",
            introspect = "no_docs",
            omit = ["motor.arming.state" $(, $omit)*],
        );
    };
}

/// The server of `$root`, which has a level `lifecycle`, with the parts of it that the features choose.
#[cfg(feature = "lifecycle-shown")]
macro_rules! shown_server {
    ($root:ident) => {
        #[cfg(feature = "lifecycle-choices")]
        server!(
            $root,
            "lifecycle.set_level|lifecycle.reset_levels|lifecycle.set_time|lifecycle.stop_without_host|lifecycle.keep_going_without_host=async, _=sync",
            []
        );
        #[cfg(all(feature = "lifecycle-holds", not(feature = "lifecycle-choices")))]
        server!($root, "_=sync", ["lifecycle.choices"]);
        #[cfg(not(any(feature = "lifecycle-holds", feature = "lifecycle-choices")))]
        server!($root, "_=sync", ["lifecycle.holds", "lifecycle.choices"]);
    };
}

mod api_impl {
    #[cfg(not(any(feature = "lifecycle-shown", feature = "lifecycle-device")))]
    server!(Bare, "_=sync", []);
    #[cfg(all(feature = "lifecycle-shown", not(feature = "lifecycle-device")))]
    shown_server!(BareShown);
    #[cfg(all(not(feature = "lifecycle-shown"), feature = "lifecycle-device"))]
    server!(Observed, "_=sync", []);
    #[cfg(all(feature = "lifecycle-shown", feature = "lifecycle-device"))]
    shown_server!(ObservedShown);
}

impl WireWeaverAsyncApiBackend for Board {
    type Medium = ();
    type Lock = wire_weaver::NoopRawMutex;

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

    fn version(&self) -> FullVersion<'_> {
        lifecycle_api::BARE_FULL_GID
    }

    fn levels(&mut self) -> Option<&mut dyn Levels> {
        Some(self)
    }
}

/// Flash that takes everything.
#[cfg(any(feature = "lifecycle-choices", feature = "lifecycle-device"))]
struct OpaqueFlash;

#[cfg(any(feature = "lifecycle-choices", feature = "lifecycle-device"))]
impl ErrorType for OpaqueFlash {
    type Error = core::convert::Infallible;
}

#[cfg(any(feature = "lifecycle-choices", feature = "lifecycle-device"))]
impl ReadNorFlash for OpaqueFlash {
    const READ_SIZE: usize = 1;

    async fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), Self::Error> {
        black_box((offset, bytes));
        Ok(())
    }

    fn capacity(&self) -> usize {
        4096
    }
}

#[cfg(any(feature = "lifecycle-choices", feature = "lifecycle-device"))]
impl NorFlash for OpaqueFlash {
    const WRITE_SIZE: usize = 8;
    const ERASE_SIZE: usize = 2048;

    async fn erase(&mut self, from: u32, to: u32) -> Result<(), Self::Error> {
        black_box((from, to));
        Ok(())
    }

    async fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), Self::Error> {
        black_box((offset, bytes));
        Ok(())
    }
}

/// The medium: takes every message.
struct Tx;

impl MessageTx for Tx {
    type Error = ();
    type Key = ();
    type PeerState = ();

    fn switch_to(&mut self, _to: (), _state: ()) {}

    async fn write_message(
        &mut self,
        kind: u8,
        priority: ww_device::Priority,
        message: &[u8],
    ) -> Result<(), ()> {
        black_box((kind, priority, message));
        black_box(Ok(()))
    }

    async fn flush(&mut self) -> Result<(), ()> {
        black_box(Ok(()))
    }

    fn reset(&mut self) {}
}

/// The medium: has a message whenever it is asked.
struct Rx([u8; 64]);

impl MessageRx for Rx {
    type Error = ();
    type Key = ();

    async fn wait_message(&mut self) -> Result<(), ()> {
        black_box(Ok(()))
    }

    fn message(&self) -> Option<((), u8, &[u8])> {
        black_box(Some(((), black_box(0u8), &self.0[..])))
    }

    fn consume(&mut self) {}

    async fn wait_connected(&mut self) {
        black_box(());
    }

    fn reset(&mut self) {}

    fn max_message_len(&self) -> usize {
        black_box(64)
    }
}

/// An opaque clock that never waits.
struct OpaqueClock;

impl Clock for OpaqueClock {
    fn now(&self) -> Instant {
        Instant::from_micros(black_box(0))
    }

    async fn wait_until(&self, at: Instant) {
        black_box(at);
    }
}

/// Without text: `panic-semihosting` formats the message, 2 KB that a firmware's own handler may not have.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        black_box(());
    }
}

/// Polls a future once: nothing here waits.
fn once<F: Future>(f: F) -> Option<F::Output> {
    let mut f = pin!(f);
    match f.as_mut().poll(&mut TaskContext::from_waker(Waker::noop())) {
        Poll::Ready(v) => Some(v),
        Poll::Pending => None,
    }
}

/// Serves opaque messages.
#[entry]
fn main() -> ! {
    static SCRATCH: ConstStaticCell<[u8; MESSAGE_LEN_MAX]> =
        ConstStaticCell::new([0; MESSAGE_LEN_MAX]);
    static EVENTS: ConstStaticCell<[u8; MESSAGE_LEN_MAX]> =
        ConstStaticCell::new([0; MESSAGE_LEN_MAX]);
    static BOARD: static_cell::StaticCell<Board> = static_cell::StaticCell::new();
    let board = BOARD.init_with(Board::new);
    let config = LinkConfig::new(
        lifecycle_api::BARE_FULL_GID,
        lifecycle_api::BARE_WIRE_VERSION,
        api_impl::api_hash(),
        api_impl::image_facts(),
        ww_client_server::COMPACT_VERSION,
    );
    let server: Server<'_, _, _, _> = Server::new(
        config,
        Tx,
        Rx([0; 64]),
        OpaqueClock,
        SCRATCH.take(),
        EVENTS.take(),
    );
    #[cfg(feature = "lifecycle-device")]
    {
        black_box(once(board.own.load(&mut board.store)).is_some());
        board.own.set(0, |own| own.level = black_box(1));
        black_box(once(board.own.persist(&mut board.store)).is_some());
    }
    #[cfg(feature = "lifecycle-shown")]
    {
        let levels = Levels::levels(board);
        #[cfg(feature = "lifecycle-choices")]
        black_box(once(board.held.load(levels, &mut board.store)).is_some());
        #[cfg(not(feature = "lifecycle-choices"))]
        board.held.set_levels(levels);
    }
    let mut server = server.with_arming(&ARMS);
    #[cfg(any(feature = "lifecycle-shown", feature = "lifecycle-device"))]
    let update = {
        static UPDATE: ConstStaticCell<[u8; MESSAGE_LEN_MAX]> =
            ConstStaticCell::new([0; MESSAGE_LEN_MAX]);
        UPDATE.take()
    };
    loop {
        if let Some(ready) = once(server.wait()) {
            black_box(once(server.handle(ready, board)));
        }
        #[cfg(feature = "lifecycle-shown")]
        {
            let changed = board.held.poll();
            if changed.last_action {
                board.mark_changed_lifecycle_last_action();
            }
            #[cfg(feature = "lifecycle-holds")]
            if changed.open_holds {
                board.mark_changed_lifecycle_open_holds();
            }
            #[cfg(feature = "lifecycle-choices")]
            if changed.levels {
                board.mark_changed_lifecycle_levels();
            }
        }
        #[cfg(feature = "lifecycle-device")]
        board.mark_changed_output();
        #[cfg(any(feature = "lifecycle-shown", feature = "lifecycle-device"))]
        {
            let now_us = OpaqueClock.now().as_micros();
            let mut sink = server.sink();
            let sent = board.poll_properties(&mut sink, (), now_us, update);
            black_box(once(sent).is_some());
        }
    }
}
