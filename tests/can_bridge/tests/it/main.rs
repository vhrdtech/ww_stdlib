//! `ww_can_bridge` on a simulated bridge board: a host reaches a node behind it, and the board's channel is
//! configured, filtered, switched and restored as the bridge promises.

use can_bridge::board::{BOARD_RATE_MAX, Board};
use can_bridge::node;
use tokio::task::LocalSet;
use wire_weaver_client::ClientConfig;
use wire_weaver_client::can::{BitRate, BusBitRates, CanBus, CanBusConfig, CanFrame, CanInterface};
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
    let bus = Bus::new(BusConfig::classic(ww_can_sim::BitRate::M1));
    let channel = bus.attach(NodeConfig {
        rx_fifo_len,
        ..NodeConfig::default()
    });
    let board = Board::start(path, vec![Some(channel), None], &before());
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
async fn receiving_names_why_the_board_is_gone() {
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
            assert!(
                error.to_string().starts_with("ww_can: link lost: "),
                "{error}"
            );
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

#[tokio::test(start_paused = true)]
async fn a_board_without_filters_passes_every_frame() {
    LocalSet::new()
        .run_until(async {
            let path = "can_bridge/no_filters";
            let bus = Bus::new(BusConfig::classic(ww_can_sim::BitRate::M1));
            let channel = bus.attach(NodeConfig::default());
            let board = Board::start_without_filters(path, vec![Some(channel)], &before());
            let other = bus.attach(NodeConfig::default());
            let bridge = Bridge::open(device(path), Some(0), classic(RATE), BridgeConfig::new())
                .await
                .expect("the board opens");
            assert!(board.channels.borrow()[0].filters.is_none());
            let standard = Frame::classic(Id::standard(0x123).expect("11 bits"), &[9]);
            let standard = standard.expect("a classic frame");
            other.send(standard).await.expect("sent");
            let frame = bridge.receive().await.expect("a frame");
            assert_eq!((frame.id, frame.extended), (0x123, false));
            bridge.close().await.expect("the channel is restored");
        })
        .await;
}
