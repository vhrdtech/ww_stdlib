//! `ww_can_bridge` on a simulated bridge board: a host reaches a node behind it, and the board's channel is
//! configured, filtered, switched and restored as the bridge promises.

use std::time::Duration;

use can_bridge::board::{BOARD_RATE_MAX, Board, Events, Optional};
use can_bridge::node;
use tokio::task::LocalSet;
use tokio::time::{sleep, timeout};
use wire_weaver_client::ClientConfig;
use wire_weaver_client::can::{
    BitRate, BusBitRates, CanBus, CanBusConfig, CanFrame, CanInterface, TakeBack,
};
use ww_can_bridge::{Bridge, BridgeConfig};
use ww_can_bus::{Baud, CanConfig, Mode, NonMatching, Options, RxOverflow, Share, Timing, TxOrder};
use ww_can_sim::{Bus, BusConfig, Frame, Id, NodeConfig};
use ww_link::can::CanNodeId;

/// The bus's bit rate, and the bridge's.
const RATE: u32 = 1_000_000;

mod uid_client {
    use wire_weaver_client::{ClientConfig, Commander, WwClient};

    /// A host's client of the node's `uid_api`.
    pub struct UidClient {
        pub cmd: Commander,
    }

    impl WwClient for UidClient {
        fn default_config() -> ClientConfig {
            ClientConfig::default()
        }

        fn try_from_cmd(cmd: Commander) -> Result<Self, wire_weaver_client::Error> {
            Ok(Self { cmd })
        }
    }

    mod api_client {
        wire_weaver::ww_codegen!(
            uid_api :: UidTest for super::UidClient,
            client = "std_client",
        );
    }
}

/// What the board's channel is configured with before a host opens it: off, at 500 kbit/s.
fn before() -> CanConfig {
    CanConfig {
        mode: Mode::Off,
        nominal: Timing::Rate {
            rate: Baud::base(500_000u32),
            sample_point: Share::try_new(875).expect("a share"),
        },
        fd: None,
        options: Options {
            one_shot: false,
            presume_ack: false,
            triple_sample: false,
            tx_pause: false,
            tx_order: TxOrder::Fifo,
            rx_overflow: RxOverflow::KeepOldest,
            edge_filtering: false,
            protocol_exception: false,
            wake_on_bus: false,
        },
        bus_off_recovery: None,
    }
}

/// The board at the in-process `path`, as a host selects it.
fn device(path: &str) -> ClientConfig {
    ClientConfig::new()
        .in_process_path(path.to_owned())
        .resolver(tests_common::resolver())
}

fn classic(rate: u32) -> BusBitRates {
    BusBitRates {
        nominal: BitRate::new(rate),
        data: None,
    }
}

/// A bus with the board's channel 0 on it (its receive FIFO `rx_fifo_len` frames long) and a channel 1 to no bus.
fn board(path: &str, rx_fifo_len: usize) -> (Bus, Board) {
    board_serving(path, rx_fifo_len, EVERYTHING)
}

const EVERYTHING: Optional = Optional {
    filters: true,
    tx_events: true,
    tx_abort: true,
};

/// [`board`] with the items of `optional` alone.
fn board_serving(path: &str, rx_fifo_len: usize, optional: Optional) -> (Bus, Board) {
    let bus = Bus::new(BusConfig::classic(ww_can_sim::BitRate::M1));
    let channel = bus.attach(NodeConfig {
        rx_fifo_len,
        ..NodeConfig::default()
    });
    let board = Board::start(path, vec![Some(channel), None], &before(), optional);
    (bus, board)
}

fn node_id(id: u8) -> CanNodeId {
    CanNodeId::new(id).expect("a node id")
}

/// An extended data frame from another node.
fn extended(id: u32, data: &[u8]) -> Frame {
    Frame::classic(Id::extended(id).expect("29 bits"), data).expect("a classic frame")
}

#[tokio::test(start_paused = true)]
async fn a_host_reaches_a_node_behind_the_bridge() {
    LocalSet::new()
        .run_until(async {
            let (bus, board) = board("can_bridge/reach", 32);
            let id = node_id(2);
            let _node = node::start(node::attach(&bus, id), id);
            let name = "ww_can#0@1M";
            let can = ww_can_bridge::open_with(
                name.to_owned(),
                device("can_bridge/reach"),
                BridgeConfig::new(),
            )
            .await
            .expect("the board opens");
            {
                let channels = board.channels.borrow();
                let config = &channels[0].config;
                assert_eq!(config.mode, Mode::Normal);
                let expected = Timing::Rate {
                    rate: Baud::base(RATE),
                    sample_point: Share::try_new(750).expect("a share"),
                };
                assert_eq!(config.nominal, expected);
                let filters = channels[0].filters.as_ref().expect("filters set");
                assert_eq!(filters.non_matching_standard, NonMatching::Reject);
                assert!(matches!(
                    filters.non_matching_extended,
                    NonMatching::Accept { .. }
                ));
                assert_eq!(channels[1].config, before(), "only channel 0 is opened");
            }

            let client = Box::pin(
                uid_client::UidClient::config(|c| {
                    c.can(name, id).resolver(tests_common::resolver())
                })
                .connect(),
            )
            .await
            .expect("the node answers through the bridge");
            let ids = client.uid().read_IDS().read().await.expect("its ids");
            assert_eq!(ids[0].value.as_slice(), node::CHIP);
            assert!(board.channels.borrow()[0].sent > 0);

            can.close().await.expect("closed");
            let channels = board.channels.borrow();
            assert_eq!(channels[0].config, before(), "restored when close returns");
            let filters = channels[0].filters.as_ref().expect("filters set");
            assert!(matches!(
                filters.non_matching_standard,
                NonMatching::Accept { .. }
            ));
            assert!(!filters.reject_remote);
        })
        .await;
}

/// Without a close, dropping the bridge restores the channel in a task of the runtime.
#[tokio::test(start_paused = true)]
async fn dropping_the_bridge_restores_the_channel_later() {
    LocalSet::new()
        .run_until(async {
            let (_bus, board) = board("can_bridge/drop", 32);
            let mut channels = board.channels.subscribe();
            let bridge = Bridge::open(
                device("can_bridge/drop"),
                Some(0),
                classic(RATE),
                BridgeConfig::new(),
            )
            .await
            .expect("the board opens");
            assert_ne!(channels.borrow_and_update()[0].config, before());
            drop(bridge);
            channels
                .wait_for(|channels| {
                    channels[0].config == before()
                        && channels[0].filters.as_ref().is_some_and(|filters| {
                            matches!(filters.non_matching_standard, NonMatching::Accept { .. })
                        })
                })
                .await
                .expect("the board runs");
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn frames_pass_both_ways_and_losses_are_counted() {
    LocalSet::new()
        .run_until(async {
            let (bus, board) = board("can_bridge/frames", 2);
            let other = bus.attach(NodeConfig::default());
            let bridge = Bridge::open(
                device("can_bridge/frames"),
                Some(0),
                classic(RATE),
                BridgeConfig::new(),
            )
            .await
            .expect("the board opens");

            let frame = CanFrame::new(0x1234, true, &[1, 2, 3]).expect("a frame");
            bridge.send(&frame).await.expect("sent");
            let received = other.recv().await.frame;
            assert_eq!(received.id().raw(), 0x1234);
            assert_eq!(received.data(), [1, 2, 3]);

            // an 11-bit frame is filtered out on the board
            let standard =
                Frame::classic(Id::standard(0x123).expect("11 bits"), &[9]).expect("a frame");
            other.send(standard).await.expect("sent");
            other.send(extended(0x100, &[1])).await.expect("sent");
            let frame = bridge.receive().await.expect("a frame");
            assert_eq!(
                (frame.id, frame.extended, frame.data()),
                (0x100, true, &[1][..])
            );
            assert_eq!(bridge.take_rx_overflows(), 0);

            // the board's FIFO holds 2 frames while it doesn't read: the third and fourth are lost
            board.hold(true);
            for n in 0..4 {
                other.send(extended(0x200 + n, &[])).await.expect("sent");
            }
            other.flush().await;
            board.hold(false);
            for n in 0..2 {
                assert_eq!(bridge.receive().await.expect("a frame").id, 0x200 + n);
            }
            other.send(extended(0x300, &[])).await.expect("sent");
            assert_eq!(bridge.receive().await.expect("a frame").id, 0x300);
            assert_eq!(bridge.take_rx_overflows(), 1, "one loss");
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn the_bit_rate_switch_reconfigures_the_channel() {
    LocalSet::new()
        .run_until(async {
            let (_bus, board) = board("can_bridge/switch", 32);
            let can = ww_can_bridge::open_with(
                "ww_can#0@1M".to_owned(),
                device("can_bridge/switch"),
                BridgeConfig::new(),
            )
            .await
            .expect("the board opens");
            assert_eq!(can.bit_rates(), Some(classic(RATE)), "as opened");
            can.set_bit_rates(classic(500_000)).await.expect("switched");
            assert_eq!(can.bit_rates(), Some(classic(500_000)));
            let switched = board.channels.borrow()[0].config.clone();
            let expected = Timing::Rate {
                rate: Baud::base(500_000u32),
                sample_point: Share::try_new(875).expect("a share"),
            };
            assert_eq!(switched.nominal, expected);
            assert_eq!(switched.mode, Mode::Normal);

            can.set_bit_rates(classic(BOARD_RATE_MAX + 1))
                .await
                .expect_err("the board can't run at it");
            assert_eq!(can.bit_rates(), Some(classic(500_000)), "still there");
            assert_eq!(board.channels.borrow()[0].config, switched);

            can.set_bit_rates(classic(RATE)).await.expect("back");
            assert_eq!(can.bit_rates(), Some(classic(RATE)));
            can.close().await.expect("closed");
            assert_eq!(board.channels.borrow()[0].config, before());
        })
        .await;
}

/// A bridge on a channel whose bit rates belong to someone else: it leaves the switch out.
struct FixedRates(Bridge);

impl CanInterface for FixedRates {
    async fn send(&self, frame: &CanFrame) -> std::io::Result<()> {
        self.0.send(frame).await
    }

    async fn receive(&self) -> std::io::Result<CanFrame> {
        self.0.receive().await
    }

    fn take_rx_overflows(&self) -> u32 {
        self.0.take_rx_overflows()
    }

    fn is_fd(&self) -> bool {
        self.0.is_fd()
    }
}

#[tokio::test(start_paused = true)]
async fn an_interface_that_cannot_switch_leaves_the_channel_alone() {
    LocalSet::new()
        .run_until(async {
            let (_bus, board) = board("can_bridge/fixed", 32);
            let bridge = Bridge::open(
                device("can_bridge/fixed"),
                Some(0),
                classic(RATE),
                BridgeConfig::new(),
            )
            .await
            .expect("the board opens");
            let opened = board.channels.borrow()[0].config.clone();
            let can =
                CanBus::attach("fixed", FixedRates(bridge), CanBusConfig::new()).expect("attached");
            assert_eq!(can.bit_rates(), None);
            let error = can
                .set_bit_rates(classic(500_000))
                .await
                .expect_err("nothing switches it");
            assert_eq!(error.kind(), std::io::ErrorKind::Unsupported, "{error}");
            assert_eq!(board.channels.borrow()[0].config, opened);
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn receiving_fails_once_the_board_is_unplugged() {
    LocalSet::new()
        .run_until(async {
            let (_bus, board) = board("can_bridge/unplug", 32);
            let bridge = Bridge::open(
                device("can_bridge/unplug"),
                Some(0),
                classic(RATE),
                BridgeConfig::new(),
            )
            .await
            .expect("the board opens");
            board.unplug();
            let error = bridge.receive().await.expect_err("the board is gone");
            assert!(error.to_string().starts_with("ww_can: "), "{error}");
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn a_channel_the_board_lacks_is_refused() {
    LocalSet::new()
        .run_until(async {
            let (_bus, _board) = board("can_bridge/lacks", 32);
            let error = Bridge::open(
                device("can_bridge/lacks"),
                Some(5),
                classic(RATE),
                BridgeConfig::new(),
            )
            .await
            .err()
            .expect("no channel 5");
            assert!(format!("{error:#}").contains("can[5]"), "{error:#}");
        })
        .await;
}

/// How long the tests watch something that must not happen.
const A_WHILE: Duration = Duration::from_millis(100);

/// Channel 0 of the board at `path`, at [`RATE`].
async fn bridge(path: &str) -> Bridge {
    let config = BridgeConfig::new();
    let bridge = Bridge::open(device(path), Some(0), classic(RATE), config).await;
    bridge.expect("the board opens")
}

fn to_send(id: u32) -> CanFrame {
    CanFrame::new(id, true, &[1]).expect("a frame")
}

#[tokio::test(start_paused = true)]
async fn a_frame_is_settled_by_its_event() {
    LocalSet::new()
        .run_until(async {
            let (bus, board) = board("can_bridge/settled", 32);
            let other = bus.attach(NodeConfig::default());
            let bridge = bridge("can_bridge/settled").await;
            bridge.check_take_back().await.expect("the board can");
            bridge.settled().await.expect("nothing waits");

            board.events.send_replace(Events::Held);
            bridge.send(&to_send(0x10)).await.expect("written");
            assert_eq!(other.recv().await.frame.id().raw(), 0x10);
            let early = timeout(A_WHILE, bridge.settled()).await;
            early.expect_err("it was on the bus, but its event did not come");
            let refused = bridge.check_take_back().await.expect_err("a frame waits");
            assert_eq!(refused.kind(), std::io::ErrorKind::WouldBlock, "{refused}");
            board.events.send_replace(Events::Told);
            bridge.settled().await.expect("the event came");
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn a_frame_taken_back_never_goes_out() {
    LocalSet::new()
        .run_until(async {
            let (bus, _board) = board("can_bridge/take_back", 32);
            let bridge = bridge("can_bridge/take_back").await;
            // nobody acknowledges: the first one stays in the controller, the others in the board's queue
            for id in 0x10..0x13 {
                bridge.send(&to_send(id)).await.expect("written");
            }
            let early = timeout(A_WHILE, bridge.settled()).await;
            early.expect_err("no frame got out");
            let found = bridge.take_back().await.expect("the board drops them");
            assert_eq!(found, TakeBack::Dropped);
            bridge.settled().await.expect("nothing waits any more");

            let other = bus.attach(NodeConfig::default());
            bridge.send(&to_send(0x20)).await.expect("written");
            bridge.settled().await.expect("acknowledged");
            assert_eq!(other.recv().await.frame.id().raw(), 0x20);
            assert!(other.try_recv().is_none(), "a frame came late");
        })
        .await;
}

/// `send` is dropped before the frame reached the board, as a redundant bus does with a stuck channel.
#[tokio::test(start_paused = true)]
async fn a_frame_on_its_way_to_the_board_is_taken_back() {
    LocalSet::new()
        .run_until(async {
            let (bus, _board) = board("can_bridge/on_its_way", 32);
            let bridge = bridge("can_bridge/on_its_way").await;
            {
                let frame = to_send(0x10);
                let mut send = std::pin::pin!(bridge.send(&frame));
                let first =
                    std::future::poll_fn(|cx| std::task::Poll::Ready(send.as_mut().poll(cx)));
                assert!(first.await.is_pending(), "the frame is only handed over");
            }
            let found = bridge.take_back().await.expect("the board drops it");
            assert_eq!(found, TakeBack::Dropped);
            let other = bus.attach(NodeConfig::default());
            sleep(A_WHILE).await;
            assert!(other.try_recv().is_none(), "a frame came late");
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn an_abort_that_comes_too_late_is_seen_as_sent() {
    LocalSet::new()
        .run_until(async {
            let (bus, board) = board("can_bridge/too_late", 32);
            let other = bus.attach(NodeConfig::default());
            let bridge = bridge("can_bridge/too_late").await;
            board.events.send_replace(Events::Held);
            bridge.send(&to_send(0x10)).await.expect("written");
            assert_eq!(other.recv().await.frame.id().raw(), 0x10);
            let tell = async {
                sleep(A_WHILE).await;
                board.events.send_replace(Events::Told);
            };
            let (found, ()) = tokio::join!(bridge.take_back(), tell);
            assert_eq!(found.expect("its event came"), TakeBack::Sent);
            bridge.settled().await.expect("it was sent");
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn a_lost_event_is_an_error() {
    LocalSet::new()
        .run_until(async {
            let (bus, board) = board("can_bridge/lost_event", 32);
            let other = bus.attach(NodeConfig::default());
            let bridge = bridge("can_bridge/lost_event").await;
            board.events.send_replace(Events::Lost);
            bridge.send(&to_send(0x10)).await.expect("written");
            other.recv().await;
            sleep(A_WHILE).await;
            board.events.send_replace(Events::Told);
            // the event of the next frame tells the loss
            bridge.send(&to_send(0x11)).await.expect("written");
            let error = bridge.settled().await.expect_err("one is unknown");
            assert!(error.to_string().contains("was lost"), "{error}");
            bridge.take_back().await.expect_err("still unknown");
            // on its own the bridge goes on
            bridge.send(&to_send(0x12)).await.expect("written");
            assert_eq!(other.recv().await.frame.id().raw(), 0x11);
            assert_eq!(other.recv().await.frame.id().raw(), 0x12);
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn settled_fails_once_the_board_is_unplugged() {
    LocalSet::new()
        .run_until(async {
            let (_bus, board) = board("can_bridge/unplug_settled", 32);
            let bridge = bridge("can_bridge/unplug_settled").await;
            bridge.send(&to_send(0x10)).await.expect("written");
            board.unplug();
            bridge.settled().await.expect_err("the board is gone");
        })
        .await;
}

/// Two boards as the channels of one bus, and boards without an item it needs.
#[tokio::test(start_paused = true)]
async fn a_board_without_an_item_is_no_channel_of_several() {
    LocalSet::new()
        .run_until(async {
            let no_events = Optional {
                tx_events: false,
                ..EVERYTHING
            };
            let no_abort = Optional {
                tx_abort: false,
                ..EVERYTHING
            };
            let boards = [
                ("left", EVERYTHING),
                ("right", EVERYTHING),
                ("no_events", no_events),
                ("no_abort", no_abort),
            ];
            let mut running = Vec::new();
            let mut channels = Vec::new();
            for (label, optional) in boards {
                let path = format!("can_bridge/several/{label}");
                running.push(board_serving(&path, 32, optional));
                let name = format!("ww_can:{label}#0@1M");
                let can = ww_can_bridge::open_with(name, device(&path), BridgeConfig::new()).await;
                channels.push(can.expect("alone it works"));
            }
            for (channel, item) in [(2, "tx_events"), (3, "tx_abort")] {
                let several = vec![channels[0].clone(), channels[channel].clone()];
                let refused = CanBus::redundant("refused", several, None).await;
                let error = refused.err().expect("an item is missing").to_string();
                assert!(error.contains(item), "{error}");
            }
            let several = channels[..2].to_vec();
            let twin = CanBus::redundant("twin", several, None)
                .await
                .expect("both boards can");
            assert_eq!(twin.channels().len(), 2);
            assert!(twin.channels().iter().all(|channel| channel.works));
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn a_board_without_filters_passes_every_frame() {
    LocalSet::new()
        .run_until(async {
            let no_filters = Optional {
                filters: false,
                ..EVERYTHING
            };
            let (bus, board) = board_serving("can_bridge/no_filters", 32, no_filters);
            let other = bus.attach(NodeConfig::default());
            let bridge = bridge("can_bridge/no_filters").await;
            assert!(board.channels.borrow()[0].filters.is_none());
            let standard = Frame::classic(Id::standard(0x123).expect("11 bits"), &[9]);
            let standard = standard.expect("a frame");
            other.send(standard).await.expect("sent");
            let frame = bridge.receive().await.expect("a frame");
            assert_eq!((frame.id, frame.extended), (0x123, false));
            bridge
                .close()
                .await
                .expect("nothing to restore but the rates");
        })
        .await;
}
