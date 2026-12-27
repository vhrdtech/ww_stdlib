//! Holds of the network's client: they end by their own time, and go on over a new connection.

use super::super::api::ApiServer;
use super::super::hub::Medium;
use super::{Api, Computer, PEER_TIMEOUT, Session, VERSION, leak, plugged_into, static_config};
use crate::PREFIX_LEN;
use core::cell::RefCell;
use core::future::{Future, ready};
use embassy_futures::select::{Either, select};
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Timer};
use std::vec;
use std::vec::Vec;
use wire_weaver::lifecycle::{
    CheckError, Event, GoingDown, HoldRule, Instant as ServerInstant, Level, LevelKey, Levels,
    Place, ResetCause, SafeValue, Start, Step,
};
use wire_weaver::shrink_wrap::{DeserializeShrinkWrap, Error as ShrinkWrapError, UNib32};
use wire_weaver::ww_version::FullVersion;
use wire_weaver::{CallContext, CriticalSectionRawMutex, EventQueue, WireWeaverAsyncApiBackend};
use ww_client_server::hold::{
    HoldEnd, HoldGranted, HoldOp, HoldState, HoldToken, Millis, write_hold,
};
use ww_client_server::resource_path;
use ww_client_server::util::{Reply, read_reply};
use ww_device::Priority;
use ww_device::lifecycle::Holds;
use ww_device::ww_link::Kind;

const TOKEN: HoldToken = HoldToken::from_random(0x5eed);
const START: Start = Start {
    cause: ResetCause::PowerOn,
    was_held: false,
};

/// The motor, the only thing that can be held.
const LEVELS: &[Level] = &[Level {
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

/// A device with a motor, and what happened to it.
pub(super) struct Bench {
    holds: Holds<1>,
    seen: RefCell<Vec<(Event, Instant)>>,
    going_down: Signal<NoopRawMutex, GoingDown>,
}

impl Bench {
    fn new() -> &'static Self {
        leak(Self {
            holds: Holds::new(),
            seen: RefCell::default(),
            going_down: Signal::new(),
        })
    }

    /// Serves the network's client as a firmware does.
    pub async fn serve(&'static self, server: ApiServer<()>) -> ! {
        let mut server = server.with_lifecycle(&self.holds);
        let mut motor = Motor(self);
        server.on_device_start(START, &mut motor).await;
        loop {
            match select(server.wait(), self.going_down.wait()).await {
                Either::First(woke) => {
                    server.handle(woke, &mut motor).await;
                }
                Either::Second(why) => server.on_going_down(why, &mut motor).await,
            }
        }
    }

    fn events(&self) -> Vec<Event> {
        self.seen.borrow().iter().map(|(event, _)| *event).collect()
    }

    /// Waits for the event after the start, and returns when it came.
    async fn next(&self, event: Event) -> Instant {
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

/// Runs `test` on a computer plugged into the bench.
fn with_bench(test: impl AsyncFnOnce(Computer, &'static Bench)) {
    let bench = Bench::new();
    plugged_into(
        Api::Bench(bench),
        |a| static_config(a.host, PREFIX_LEN),
        async |pc| test(pc, bench).await,
    );
}

/// The value the motor's hold answers `op` with.
async fn ask(pc: &Computer, client: &mut Session, op: HoldOp<'_>) -> Vec<u8> {
    let mut buf = [0; 64];
    let request = write_hold(&mut buf, 7, Priority::NORMAL, &resource_path([0]), &op).unwrap();
    client.send_bytes(pc, Kind::Data0 as u8, request).await;
    let event = client.wait_for(Kind::Data2).await;
    match read_reply(&event).unwrap() {
        (7, Reply::Ran(value)) => value.to_vec(),
        other => panic!("{other:?}"),
    }
}

async fn take(pc: &Computer, client: &mut Session, time: u32) {
    let op = HoldOp::Take {
        token: TOKEN,
        time: Some(Millis::new(UNib32(time))),
        who: "ramp test",
    };
    let answer = ask(pc, client, op).await;
    let granted = HoldGranted::from_ww_bytes(&answer).unwrap();
    assert_eq!(granted.time, Millis::new(UNib32(time)));
}

async fn assert_still_held(pc: &Computer, client: &mut Session, why: &str) {
    let answer = ask(pc, client, HoldOp::Feed { token: TOKEN }).await;
    let state = HoldState::from_ww_bytes(&answer).unwrap();
    assert!(matches!(state, HoldState::Held), "{why}: {state:?}");
}

/// The end of a program, a computer or a cable: nothing more is heard, and no connection ends.
#[test]
fn a_silent_holder_loses_its_hold_before_its_place() {
    const HOLD: Duration = Duration::from_millis(200);
    assert!(HOLD * 2 < PEER_TIMEOUT, "the hold time is the shorter one");
    for medium in [Medium::Udp, Medium::WebSocket] {
        with_bench(async |pc, bench| {
            let mut client = Session::start(&pc, medium, 5000).await;
            let taken = Instant::now();
            take(&pc, &mut client, 200).await;
            let lost = bench.next(Event::Lost).await;
            assert_eq!(
                pc.medium(),
                Some(medium),
                "the transport still waits for the client"
            );
            assert!(lost - taken >= HOLD, "{medium:?}: {:?}", lost - taken);
            // the place is given back as without a hold
            pc.freed().await;
            Session::start(&pc, Medium::WebSocket, 0).await;
        });
    }
}

/// No client is left, so only the holds wake the server.
#[test]
fn a_hold_ends_in_time_without_a_connection() {
    for medium in [Medium::Udp, Medium::WebSocket] {
        with_bench(async |pc, bench| {
            let mut client = Session::start(&pc, medium, 5000).await;
            let taken = Instant::now();
            take(&pc, &mut client, 400).await;
            client.disconnect(&pc).await;
            pc.freed().await;
            assert_eq!(
                bench.events(),
                [Event::Start(START)],
                "the hold is not the session's"
            );
            let lost = bench.next(Event::Lost).await;
            assert!(lost - taken >= Duration::from_millis(400), "{medium:?}");
            assert_eq!(pc.medium(), None);
        });
    }
}

/// How the holder's first connection ends.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Cut {
    /// The program says goodbye.
    Disconnected,
    /// The computer closes it, as for a program that was killed.
    Reset,
    /// Not at all: the program goes on with another one.
    Silent,
    /// Not at all, and only the peer timeout makes room for another one.
    TimedOut,
}

#[test]
fn a_holder_goes_on_over_a_new_connection() {
    use Medium::{Udp, WebSocket};
    for (first, cut, second) in [
        (Udp, Cut::Disconnected, Udp),
        (Udp, Cut::Silent, Udp),
        (Udp, Cut::TimedOut, WebSocket),
        (WebSocket, Cut::Disconnected, WebSocket),
        (WebSocket, Cut::Reset, WebSocket),
        (WebSocket, Cut::Reset, Udp),
        (WebSocket, Cut::TimedOut, WebSocket),
    ] {
        with_bench(async |pc, bench| {
            let why = std::format!("{first:?}, {cut:?}, {second:?}");
            let mut client = Session::start(&pc, first, 5000).await;
            take(&pc, &mut client, 20_000).await;
            match cut {
                Cut::Disconnected => client.disconnect(&pc).await,
                Cut::Reset => client.reset(),
                Cut::Silent | Cut::TimedOut => {}
            }
            if cut != Cut::Silent {
                pc.freed().await;
            }
            let mut again = Session::start(&pc, second, 5001).await;
            assert_still_held(&pc, &mut again, &why).await;
            assert_eq!(bench.events(), [Event::Start(START)], "{why}");
            let end = HoldOp::End {
                token: TOKEN,
                how: HoldEnd::Closed,
            };
            ask(&pc, &mut again, end).await;
            bench.next(Event::Closed).await;
        });
    }
}

/// A program that starts its session again on the connection it has.
#[test]
fn a_new_session_keeps_the_hold() {
    for medium in [Medium::Udp, Medium::WebSocket] {
        with_bench(async |pc, bench| {
            let mut client = Session::start(&pc, medium, 5000).await;
            take(&pc, &mut client, 20_000).await;
            client.say_hello(&pc).await;
            client.set_up(&pc).await;
            assert_still_held(&pc, &mut client, "a new session").await;
            assert_eq!(bench.events(), vec![Event::Start(START)]);
        });
    }
}

#[test]
fn going_down_ends_the_clients_hold() {
    with_bench(async |pc, bench| {
        let mut client = Session::start(&pc, Medium::Udp, 5000).await;
        take(&pc, &mut client, 20_000).await;
        bench.going_down.signal(GoingDown::Reboot);
        bench.next(Event::GoingDown(GoingDown::Reboot)).await;
        let answer = ask(&pc, &mut client, HoldOp::Feed { token: TOKEN }).await;
        let state = HoldState::from_ww_bytes(&answer).unwrap();
        assert!(matches!(state, HoldState::Ended { .. }), "{state:?}");
    });
}
