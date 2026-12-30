//! Levels that the network's client arms: they end by their own time, and go on over a new connection.

use super::super::hub::Medium;
use super::bench::{Bench, Cut, LEVELS, START, Table};
use super::{Api, Computer, PEER_TIMEOUT, Session, frame, plugged_into, static_config};
use crate::PREFIX_LEN;
use core::future::pending;
use embassy_futures::select::{Either, select};
use embassy_time::{Duration, Instant};
use std::vec::Vec;
use wire_weaver::lifecycle::{ArmTable, Event, GoingDown};
use wire_weaver::shrink_wrap::{DeserializeShrinkWrap, SerializeShrinkWrap, UNib32};
use ww_arming::calls::{ARM, ArmArgs, DISARM, DisarmArgs, PING, PingArgs};
use ww_arming::{ArmId, End, Ended, Granted, NotArmed, Take};
use ww_client_server::builder::{PlainKind, write_request};
use ww_client_server::hold::Millis;
use ww_client_server::resource_path;
use ww_client_server::util::{Reply, read_reply};
use ww_device::Priority;
use ww_device::arming::Arms;
use ww_device::ww_link::Kind;

const ID: ArmId = ArmId::from_random(0x5eed);

/// The trait is item 1 of the motor.
static ARMING: ArmTable = ArmTable {
    levels: LEVELS,
    items: &[Some(1)],
    version: ww_arming::ARMING_FULL_GID.version,
};

/// Runs `test` on a computer plugged into the bench.
fn with_bench(test: impl AsyncFnOnce(Computer, &'static Bench)) {
    let bench = Bench::new(Table::Arms(Arms::new(&ARMING)));
    plugged_into(
        Api::Bench(bench),
        |a| static_config(a.host, PREFIX_LEN),
        async |pc| test(pc, bench).await,
    );
}

/// A call of the motor's `Arming`, as its bytes.
fn call(method: u32, args: &impl SerializeShrinkWrap) -> Vec<u8> {
    let (mut buf, mut args_buf) = ([0; 64], [0; 48]);
    let args = args.to_ww_bytes(&mut args_buf).unwrap();
    let path = resource_path([0, 1, method]);
    let kind = PlainKind::Call(args);
    let request = write_request(&mut buf, 7, Priority::NORMAL, &path, kind).unwrap();
    request.to_vec()
}

/// The value the device answers a call with.
async fn ask(pc: &Computer, client: &mut Session, request: &[u8]) -> Vec<u8> {
    client.send_bytes(pc, Kind::Data0 as u8, request).await;
    let event = client.wait_for(Kind::Data2).await;
    match read_reply(&event).unwrap() {
        (7, Reply::Ran(value)) => value.to_vec(),
        other => panic!("{other:?}"),
    }
}

async fn arm(pc: &Computer, client: &mut Session, time: u32) {
    let args = ArmArgs {
        id: ID,
        take: Take {
            time: Some(Millis::new(UNib32(time))),
            who: "ramp test",
        },
    };
    let answer = ask(pc, client, &call(ARM, &args)).await;
    let granted = Granted::from_ww_bytes(&answer).unwrap();
    assert_eq!(granted.time, Millis::new(UNib32(time)));
    assert!(!granted.keeps_going, "nobody chose that");
}

async fn ping(pc: &Computer, client: &mut Session) -> Result<(), NotArmed> {
    let answer = ask(pc, client, &call(PING, &PingArgs { id: ID })).await;
    <Result<(), NotArmed>>::from_ww_bytes(&answer).unwrap()
}

/// The end of a program, a computer or a cable: nothing more is heard, and no connection ends.
#[test]
fn a_silent_program_loses_its_level_before_its_place() {
    const TIME: Duration = Duration::from_millis(200);
    assert!(
        TIME * 2 < PEER_TIMEOUT,
        "the time in force is the shorter one"
    );
    for medium in [Medium::Udp, Medium::WebSocket] {
        with_bench(async |pc, bench| {
            let mut client = Session::start(&pc, medium, 5000).await;
            let armed = Instant::now();
            arm(&pc, &mut client, 200).await;
            let lost = bench.next(Event::Lost).await;
            assert_eq!(
                pc.medium(),
                Some(medium),
                "the transport still waits for the client"
            );
            assert!(lost - armed >= TIME, "{medium:?}: {:?}", lost - armed);
            // the place is given back as without an armed level
            pc.freed().await;
            Session::start(&pc, Medium::WebSocket, 0).await;
        });
    }
}

/// No client is left, so only the armed level wakes the server.
#[test]
fn an_arming_ends_in_time_without_a_connection() {
    for medium in [Medium::Udp, Medium::WebSocket] {
        with_bench(async |pc, bench| {
            let mut client = Session::start(&pc, medium, 5000).await;
            let armed = Instant::now();
            arm(&pc, &mut client, 400).await;
            client.disconnect(&pc).await;
            pc.freed().await;
            assert_eq!(
                bench.events(),
                [Event::Start(START)],
                "the arming is not the session's"
            );
            let lost = bench.next(Event::Lost).await;
            assert!(lost - armed >= Duration::from_millis(400), "{medium:?}");
            assert_eq!(pc.medium(), None);
        });
    }
}

#[test]
fn a_program_goes_on_over_a_new_connection() {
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
            arm(&pc, &mut client, 20_000).await;
            match cut {
                Cut::Disconnected => client.disconnect(&pc).await,
                Cut::Reset => client.reset(),
                Cut::Silent | Cut::TimedOut => {}
            }
            if cut != Cut::Silent {
                pc.freed().await;
            }
            let mut again = Session::start(&pc, second, 5001).await;
            assert_eq!(ping(&pc, &mut again).await, Ok(()), "{why}");
            assert_eq!(bench.events(), [Event::Start(START)], "{why}");
            let done = DisarmArgs {
                id: ID,
                how: End::Closed,
            };
            ask(&pc, &mut again, &call(DISARM, &done)).await;
            bench.next(Event::Closed).await;
        });
    }
}

/// A program that starts its session again on the connection it has.
#[test]
fn a_new_session_keeps_the_arming() {
    for medium in [Medium::Udp, Medium::WebSocket] {
        with_bench(async |pc, bench| {
            let mut client = Session::start(&pc, medium, 5000).await;
            arm(&pc, &mut client, 20_000).await;
            client.say_hello(&pc).await;
            client.set_up(&pc).await;
            assert_eq!(ping(&pc, &mut client).await, Ok(()), "{medium:?}");
            assert_eq!(bench.events(), [Event::Start(START)]);
        });
    }
}

#[test]
fn going_down_ends_the_clients_arming() {
    with_bench(async |pc, bench| {
        let mut client = Session::start(&pc, Medium::Udp, 5000).await;
        arm(&pc, &mut client, 20_000).await;
        bench.going_down.signal(GoingDown::Reboot);
        bench.next(Event::GoingDown(GoingDown::Reboot)).await;
        let refused = ping(&pc, &mut client).await;
        let Err(NotArmed::Ended(end)) = refused else {
            panic!("{refused:?}");
        };
        assert_eq!(end.why, Ended::GoingDown);
    });
}

/// A program that pings and never reads an answer: the device can't send, lets go of it, and the level goes safe.
#[test]
fn a_program_that_reads_nothing_loses_its_level() {
    with_bench(async |pc, bench| {
        let mut client = Session::start(&pc, Medium::WebSocket, 0).await;
        arm(&pc, &mut client, 200).await;
        let Session::WebSocket(mut socket) = client else {
            unreachable!("the client is on a WebSocket");
        };
        let ping = frame(Kind::Data0 as u8, &call(PING, &PingArgs { id: ID }));
        let pings = async {
            let mut rest = &ping[..];
            // the write fails once the device ended the connection
            while let Ok(sent) = socket.write(rest).await {
                rest = &rest[sent..];
                if rest.is_empty() {
                    rest = &ping;
                }
            }
            pending::<()>().await;
        };
        match select(pings, bench.next(Event::Lost)).await {
            Either::First(()) => unreachable!("the pings never end"),
            Either::Second(_) => {}
        }
    });
}
