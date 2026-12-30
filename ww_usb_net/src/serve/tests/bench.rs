//! A device with one motor that a program holds or arms, for the tests of both.

use super::super::api::ApiServer;
use super::{VERSION, leak};
use core::cell::RefCell;
use core::future::{Future, ready};
use embassy_futures::select::{Either, select};
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Instant, Timer};
use std::vec::Vec;
use wire_weaver::lifecycle::{
    CheckError, Event, GoingDown, HoldRule, Instant as ServerInstant, Level, LevelKey, Levels,
    Place, ResetCause, SafeValue, Start, Step,
};
use wire_weaver::shrink_wrap::{Error as ShrinkWrapError, UNib32};
use wire_weaver::ww_version::FullVersion;
use wire_weaver::{CallContext, CriticalSectionRawMutex, EventQueue, WireWeaverAsyncApiBackend};
use ww_client_server::hold::Millis;
#[cfg(feature = "arming")]
use ww_device::arming::Arms;
#[cfg(feature = "lifecycle")]
use ww_device::lifecycle::Holds;

pub const START: Start = Start {
    cause: ResetCause::PowerOn,
    was_held: false,
};

/// The motor, the only thing a program can have.
pub const LEVELS: &[Level] = &[Level {
    key: LevelKey::new(1),
    path: &[Some(0)],
    first: Place::new(0).expect("the first place"),
    elements: ww_client_server::ww_si::Fixed::new(1),
    hold: Some(HoldRule {
        required: true,
        keep_going: false,
        time: Millis::new(500),
        time_max: Millis::new(20_000),
    }),
    limit: None,
}];

/// Which program has the motor.
#[cfg_attr(
    all(feature = "lifecycle", feature = "arming"),
    expect(
        clippy::large_enum_variant,
        reason = "a test makes one, and leaks it as the static of a device"
    )
)]
pub enum Table {
    #[cfg(feature = "lifecycle")]
    Holds(Holds<1>),
    #[cfg(feature = "arming")]
    Arms(Arms<1>),
}

/// A device with a motor, and what happened to it.
pub struct Bench {
    pub table: Table,
    pub going_down: Signal<NoopRawMutex, GoingDown>,
    seen: RefCell<Vec<(Event, Instant)>>,
}

/// Serves the network's client with `$server` as a firmware does.
macro_rules! serve {
    ($bench:expr, $server:expr) => {{
        let mut server = $server;
        let mut motor = Motor($bench);
        server.on_device_start(START, &mut motor).await;
        loop {
            match select(server.wait(), $bench.going_down.wait()).await {
                Either::First(woke) => {
                    server.handle(woke, &mut motor).await;
                }
                Either::Second(why) => server.on_going_down(why, &mut motor).await,
            }
        }
    }};
}

impl Bench {
    pub fn new(table: Table) -> &'static Self {
        leak(Self {
            table,
            going_down: Signal::new(),
            seen: RefCell::default(),
        })
    }

    pub async fn serve(&'static self, server: ApiServer<()>) -> ! {
        match &self.table {
            #[cfg(feature = "lifecycle")]
            Table::Holds(holds) => serve!(self, server.with_lifecycle(holds)),
            #[cfg(feature = "arming")]
            Table::Arms(arms) => serve!(self, server.with_arming(arms)),
        }
    }

    pub fn events(&self) -> Vec<Event> {
        self.seen.borrow().iter().map(|(event, _)| *event).collect()
    }

    /// Waits for the event after the start, and returns when it came.
    pub async fn next(&self, event: Event) -> Instant {
        while self.seen.borrow().len() < 2 {
            Timer::after_millis(1).await;
        }
        assert_eq!(self.events(), [Event::Start(START), event]);
        self.seen.borrow()[1].1
    }
}

struct Motor(&'static Bench);

impl WireWeaverAsyncApiBackend for Motor {
    type Medium = ();
    type Lock = CriticalSectionRawMutex;

    fn process_bytes<'a>(
        &mut self,
        _origin: &CallContext,
        _out: &mut EventQueue<'_, Self::Lock>,
        _medium: (),
        _data: &[u8],
        _scratch: &'a mut [u8],
    ) -> impl Future<Output = Result<&'a [u8], ShrinkWrapError>> {
        ready(Ok(&[][..]))
    }

    fn version(&self) -> FullVersion<'_> {
        VERSION
    }

    fn levels(&mut self) -> Option<&mut dyn Levels> {
        Some(self)
    }
}

impl Levels for Motor {
    fn levels(&self) -> &'static [Level] {
        LEVELS
    }

    fn forget(&mut self, _place: Place) {}

    fn step(&mut self, _place: Place, event: Event, _now: ServerInstant) -> Step {
        self.0.seen.borrow_mut().push((event, Instant::now()));
        Step::Done
    }

    fn safe_value<'b>(
        &mut self,
        _place: Place,
        _event: Event,
        _index: usize,
        _path: &'b mut [UNib32],
        _value: &'b mut [u8],
    ) -> Result<Option<SafeValue<'b>>, ShrinkWrapError> {
        Ok(None)
    }

    fn check(&self, _path: &[UNib32], _value: &[u8]) -> Result<(), CheckError> {
        Err(CheckError::NotWritable)
    }
}

/// How the first connection of a program with the motor ends.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Cut {
    /// The program says goodbye.
    Disconnected,
    /// The computer closes it, as for a program that was killed.
    Reset,
    /// Not at all: the program goes on with another one.
    Silent,
    /// Not at all, and only the peer timeout makes room for another one.
    TimedOut,
}
