//! Firmware updates through a chip's boot ROM, following the device there and back (CLT-21): the RP2040 / RP2350
//! boot ROM in BOOTSEL mode over PICOBOOT ([`ww_picoboot`]) and the STM32 system bootloader over DfuSe
//! ([`ww_stm32_dfu`], CLT-34).
//!
//! The firmware reports the serial number the boot ROM reports, so the host finds the same unit in every mode.
//! [`wire_weaver_client::follow::Follow`] does the waiting; this crate knows the boot ROMs' USB ids, opens them and
//! writes the image. The sequence for an RP2350 that updates in the boot ROM
//! (`ww_dfu::BootControl::reboot(BootTarget::Updater)` on a firmware whose USB serial number is the chip id, in the
//! format the boot ROM uses):
//! ```ignore
//! let serial = device_info.serials[0].clone(); // before rebooting
//! app.boot().reboot(BootTarget::Updater).call().await?;
//! drop(app);
//! let back = ww_boot_rom::rp2_update(&serial, &image, &mut ()).await?; // finds BOOTSEL, flashes, reboots
//! let app = App::config(|c| c.usb().serial_eq(serial)).connect().await?;
//! ```
//!
//! On an RP2350 with a partition table the image goes where [`ab::plan`] says: into the A/B partition that did not
//! boot, booted with `FLASH_UPDATE` (a try-before-you-buy image runs on trial until it buys itself).

use std::time::Duration;

use tokio::time::Instant;
use wire_weaver_client::DeviceInfo;
use wire_weaver_client::follow::{Bus, Follow, FollowError, is_wire_weaver, usb_match};
use ww_usb_id::{UsbId, UsbMatch};

pub use ww_picoboot;
pub use ww_stm32_dfu;

use ww_picoboot::proto::{RP2040_BOOTSEL_PID, RP2350_BOOTSEL_PID, RPI_VID};
use ww_stm32_dfu::proto::{ROM_DFU_PID, ST_VID};

pub mod ab;
mod rp;
#[cfg(feature = "sim")]
pub mod sim;
mod stm32;
pub mod stm32g0;

pub use rp::{rp2_update, rp2_update_planned_with, rp2_update_with};
pub use stm32::{stm32_dfu_update, stm32_dfu_update_with};

/// What a USB device turned out to be.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A WireWeaver device: it reports an API id.
    WireWeaver,
    /// A Raspberry Pi RP2040 / RP2350 boot ROM in BOOTSEL mode, ready for PICOBOOT.
    RpBootsel,
    /// An STM32 system bootloader in DFU mode (`0483:df11`), ready for DfuSe.
    Stm32Dfu,
    /// Something else.
    Other,
}

impl Kind {
    /// What `info` is.
    pub fn of(info: &DeviceInfo) -> Self {
        if is_rp_bootsel(info) {
            Self::RpBootsel
        } else if is_stm32_dfu(info) {
            Self::Stm32Dfu
        } else if is_wire_weaver(info) {
            Self::WireWeaver
        } else {
            Self::Other
        }
    }
}

/// Whether `info` is an RP2040 or RP2350 boot ROM in BOOTSEL mode.
pub fn is_rp_bootsel(info: &DeviceInfo) -> bool {
    [RP2040_BOOTSEL_PID, RP2350_BOOTSEL_PID]
        .into_iter()
        .any(|pid| usb_match(UsbMatch::id(UsbId::new(RPI_VID, pid)))(info))
}

/// Whether `info` is an STM32 system bootloader in DFU mode.
pub fn is_stm32_dfu(info: &DeviceInfo) -> bool {
    usb_match(UsbMatch::id(UsbId::new(ST_VID, ROM_DFU_PID)))(info)
}

/// The serial number the STM32 system bootloader reports for a chip with unique id words `uid`, see
/// [`ww_stm32_dfu::rom_serial`] (not yet checked on an H72x).
///
/// A firmware that reports the same serial number can be followed into the bootloader and back.
pub fn stm32_serial(uid: [u32; 3]) -> String {
    ww_stm32_dfu::rom_serial(uid)
}

/// The serial number the RP2350 boot ROM reports in BOOTSEL mode for `chip_id`: 16 upper case hex digits. A firmware
/// that reports the same serial number can be followed into BOOTSEL and back.
pub fn rp2350_serial(chip_id: u64) -> String {
    format!("{chip_id:016X}")
}

/// Wait for the RP2040 / RP2350 boot ROM in BOOTSEL mode with the serial number `follow` waits for.
pub async fn back_in_bootsel(
    follow: &Follow,
    bus: &mut impl Bus,
    timeout: Duration,
) -> Result<DeviceInfo, FollowError> {
    follow
        .back(bus, timeout, "no BOOTSEL device", is_rp_bootsel)
        .await
}

/// Wait for the STM32 system bootloader in DFU mode with the serial number `follow` waits for.
pub async fn back_in_stm32_dfu(
    follow: &Follow,
    bus: &mut impl Bus,
    timeout: Duration,
) -> Result<DeviceInfo, FollowError> {
    follow
        .back(bus, timeout, "no STM32 DFU device", is_stm32_dfu)
        .await
}

/// Why an update through a boot ROM failed.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    /// The device did not show up in the boot ROM, or did not come back.
    #[error(transparent)]
    Follow(#[from] FollowError),
    /// PICOBOOT failed.
    #[error("{serial} in BOOTSEL: {source}")]
    Picoboot {
        serial: String,
        source: ww_picoboot::Error,
    },
    /// The image has no place on the board as it is (RP2350 partition tables, [`ab::plan`]).
    #[error("{serial} in BOOTSEL: {source}")]
    Plan {
        serial: String,
        source: ab::PlanError,
    },
    /// DfuSe failed.
    #[error("{serial} in the STM32 DFU bootloader: {source}")]
    Stm32Dfu {
        serial: String,
        source: ww_stm32_dfu::Error,
    },
}

/// How long each step of [`rp2_update_with`] and [`stm32_dfu_update_with`] may take.
#[derive(Clone, Debug)]
pub struct Timeouts {
    /// From the reboot request until the boot ROM enumerates (BOOTSEL, STM32 DFU).
    pub to_bootsel: Duration,
    /// From the reboot out of BOOTSEL until the firmware enumerates.
    pub to_app: Duration,
    /// How long opening the DFU interface is retried after the bootloader showed up in the listing: it can be
    /// listed before the host's USB stack lets it be opened (permissions, a driver still binding).
    pub open: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            to_bootsel: Duration::from_secs(10),
            to_app: Duration::from_secs(10),
            open: Duration::from_secs(3),
        }
    }
}

/// How often [`open_retrying`] tries again.
const OPEN_RETRY: Duration = Duration::from_millis(100);

/// `open`, tried again every 100 ms until it works or `within` is over; the last error otherwise. A device just
/// listed can refuse to open for a moment (udev still setting its permissions, a driver binding).
pub async fn open_retrying<I, E: std::fmt::Display>(
    open: impl AsyncFn() -> Result<I, E>,
    within: Duration,
) -> Result<I, E> {
    let deadline = Instant::now() + within;
    loop {
        match open().await {
            Ok(io) => return Ok(io),
            Err(e) if Instant::now() >= deadline => return Err(e),
            Err(e) => {
                tracing::debug!("opening the boot ROM's interface: {e}, trying again");
                tokio::time::sleep(OPEN_RETRY).await;
            }
        }
    }
}
