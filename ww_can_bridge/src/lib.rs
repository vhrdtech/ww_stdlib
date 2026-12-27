//! A WireWeaver device that serves `ww_can_bus::Can`, such as a USB-to-CAN bridge, as a CAN interface of the host's
//! bus (`wire_weaver_client::can`): the host then reaches the nodes behind it by calls and Chorus, as through a
//! `gs_usb` adapter or `SocketCAN`.
//!
//! The bus name is `ww_can[:SERIAL][#CHANNEL]@BITRATE[/DATA_BITRATE]`, the device's user label works as its serial:
//!
//! | Name                          | Opens                                                              |
//! |-------------------------------|--------------------------------------------------------------------|
//! | `ww_can@500k`                 | the only USB device serving `ww_can_bus`, its only channel, classic CAN at 500 kbit/s |
//! | `ww_can:0035003A5642#1@1M/5M` | channel 1 of the device with that serial, CAN FD with a 5 Mbit/s data phase |
//! | `ww_can:left@500k`            | the device with the user label `left`                               |
//!
//! The device serves `Can` once, or as an array (`ww_impl!(can[]: ww_can_bus::Can)`); `#CHANNEL` is the index into
//! the array. `ww_std_cli` registers [open] and [list] for the `ww_can` prefix, so `ww` takes these names wherever it
//! takes a CAN bus and `ww list --can` shows them.
//!
//! Opening saves the channel's configuration, configures it for the bus (bit rates, sample points from
//! [`BridgeConfig`]) and lets only 29-bit frames through, where the device has filters. `CanBus::close` restores the
//! saved configuration and accepts every frame again before it returns; dropping the bus without it starts the same
//! restore in a task of the runtime.
//!
//! A bridge is a channel of a redundant bus (`CanBus::redundant`) if its device serves `tx_events` and `tx_abort`: a
//! frame counts as sent only by its event, and a frame that did not get out is dropped on the device.

mod adapters;
mod channel;
mod handed;
mod interface;

use anyhow::Context as _;
use wire_weaver_client::ClientConfig;
use wire_weaver_client::can::{
    AdapterName, BitRate, BusBitRates, CanBus, CanBusConfig, CanFormat, ListFuture, OpenFuture,
};
use ww_can_bus::Share;

pub use interface::Bridge;

/// The bus-name prefix of a `ww_can_bus` device: `ww_can[:SERIAL][#CHANNEL]@BITRATE[/DATA_BITRATE]`.
pub const PREFIX: &str = "ww_can";

/// How a bridge takes part in the bus besides its bit rates, which the bus name gives.
#[derive(Copy, Clone, Debug, Default)]
pub struct BridgeConfig {
    sample_point: Option<Share>,
    data_sample_point: Option<Share>,
    bus: CanBusConfig,
}

impl BridgeConfig {
    /// Sample points as `CiA` recommends for each bit rate, the host's default node on the bus.
    pub const fn new() -> Self {
        Self {
            sample_point: None,
            data_sample_point: None,
            bus: CanBusConfig::new(),
        }
    }

    /// The sample point of the nominal (arbitration) phase, instead of [`default_sample_point`]'s.
    pub const fn sample_point(mut self, sample_point: Share) -> Self {
        self.sample_point = Some(sample_point);
        self
    }

    /// The sample point of the CAN FD data phase, instead of [`default_sample_point`]'s.
    pub const fn data_sample_point(mut self, sample_point: Share) -> Self {
        self.data_sample_point = Some(sample_point);
        self
    }

    /// How the host takes part in the bus; its format follows the bus name (CAN FD with a data bit rate).
    pub const fn bus(mut self, bus: CanBusConfig) -> Self {
        self.bus = bus;
        self
    }
}

/// The sample point CAN in Automation recommends at `rate`: 87.5 % up to 500 kbit/s, 80 % up to 800 kbit/s, 75 %
/// above, as `gs_usb` adapters are set.
///
/// # Panics
///
/// Never: every sample point of the table is below 1000 ‰.
pub fn default_sample_point(rate: BitRate) -> Share {
    let per_mille = match rate.get() {
        800_001.. => 750,
        500_001.. => 800,
        _ => 875,
    };
    Share::try_new(per_mille).expect("below 1000 ‰")
}

/// Opens the USB device a `ww_can` bus name names and attaches it as `name`: the opener `ww_std_cli` registers.
pub fn open(name: String) -> OpenFuture {
    Box::pin(async move {
        let adapter = AdapterName::parse(PREFIX, &name)?;
        let devices = wire_weaver_client::list_usb_devices()
            .await
            .context("listing USB devices")?;
        let resolver = ww_snapshots::Resolver::global();
        let serves = |api: &_| adapters::serves_can(resolver, api);
        let serial = adapters::pick(&devices, serves, &adapter)?;
        let device = ClientConfig::new().usb().serial_eq(serial);
        open_with(name, device, BridgeConfig::new()).await
    })
}

/// The devices [open] opens now, with the name of each; opens none: what `ww_std_cli` registers with it.
pub fn list() -> ListFuture {
    Box::pin(adapters::list())
}

/// Opens the device `device` selects, the channel and bit rates the `ww_can` bus name `name` gives, and attaches it
/// as `name`. The serial in `name` is not looked at: `device` selects the device.
///
/// # Errors
///
/// `name` is not a `ww_can` name, the device is not found or doesn't serve `ww_can_bus::Can` (at that channel, on
/// this crate's wire line), or the channel refuses the configuration.
pub async fn open_with(
    name: String,
    device: ClientConfig,
    config: BridgeConfig,
) -> anyhow::Result<CanBus> {
    let adapter = AdapterName::parse(PREFIX, &name)?;
    let format = match adapter.rates.data {
        Some(_) => CanFormat::Fd { rate_switch: true },
        None => CanFormat::Classic,
    };
    let bridge = Bridge::open(device, adapter.channel, adapter.rates, config)
        .await
        .with_context(|| format!("CAN bus {name}"))?;
    CanBus::attach(name, bridge, config.bus.format(format))
}

/// The bit timing the bridge asks the channel for.
fn timing(rate: BitRate, sample_point: Option<Share>) -> ww_can_bus::Timing {
    ww_can_bus::Timing::Rate {
        rate: ww_can_bus::Baud::base(rate.get()),
        sample_point: sample_point.unwrap_or_else(|| default_sample_point(rate)),
    }
}

/// What the channel is configured with for `rates`.
fn bus_config(rates: BusBitRates, config: &BridgeConfig) -> ww_can_bus::CanConfig {
    use ww_can_bus::{CanConfig, FdConfig, Mode, Options, RxOverflow, Tdc, TxOrder};
    CanConfig {
        mode: Mode::Normal,
        nominal: timing(rates.nominal, config.sample_point),
        fd: rates.data.map(|data| FdConfig {
            data: timing(data, config.data_sample_point),
            tdc: Tdc::Auto,
            iso: true,
        }),
        options: Options {
            one_shot: false,
            presume_ack: false,
            triple_sample: false,
            tx_pause: false,
            // a split message's frames must stay in order
            tx_order: TxOrder::Fifo,
            rx_overflow: RxOverflow::KeepOldest,
            edge_filtering: false,
            protocol_exception: true,
            wake_on_bus: false,
        },
        // unsigned: a device may be built without signed number types
        bus_off_recovery: Some(ww_can_bus::Second::base(0u8)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_points_follow_the_bit_rate() {
        for (rate, per_mille) in [
            (125_000, 875),
            (500_000, 875),
            (800_000, 800),
            (1_000_000, 750),
            (5_000_000, 750),
        ] {
            assert_eq!(
                default_sample_point(BitRate::new(rate)).get(),
                per_mille,
                "{rate}"
            );
        }
    }
}
