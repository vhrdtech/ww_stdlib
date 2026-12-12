//! Updates in the RP2040 / RP2350 boot ROM over PICOBOOT.

use wire_weaver_client::DeviceInfo;
use wire_weaver_client::follow::{Bus, Follow, UsbBus};
use ww_picoboot::proto::{REBOOT_DELAY, Reboot2};
use ww_picoboot::{Image, PicobootIo, Progress};

use crate::{Timeouts, UpdateError, back_in_bootsel};

/// [`rp2_update_with`] on real USB devices.
pub async fn rp2_update(
    serial: &str,
    image: &Image,
    progress: &mut impl Progress,
) -> Result<DeviceInfo, UpdateError> {
    rp2_update_with(
        &Follow::new(serial),
        &mut UsbBus,
        async |info: &DeviceInfo| {
            let serial = info.serials.first().cloned().unwrap_or_default();
            ww_picoboot::usb::NusbIo::open_by_serial(&serial).await
        },
        image,
        progress,
        Timeouts::default(),
    )
    .await
}

/// The second half of an update in the RP2040 / RP2350 boot ROM, after the firmware was asked to reboot into BOOTSEL.
///
/// Wait for the boot ROM with the same serial number, `open` its PICOBOOT interface, write `image` into flash and
/// verify it, reboot, wait for the firmware to come back. Returns the device as it came back, connect to it by its
/// serial number.
pub async fn rp2_update_with<I: PicobootIo>(
    follow: &Follow,
    bus: &mut impl Bus,
    open: impl AsyncFnOnce(&DeviceInfo) -> Result<I, ww_picoboot::Error>,
    image: &Image,
    progress: &mut impl Progress,
    timeouts: Timeouts,
) -> Result<DeviceInfo, UpdateError> {
    let picoboot_err = |source| UpdateError::Picoboot {
        serial: follow.serial.clone(),
        source,
    };
    let bootsel = back_in_bootsel(follow, bus, timeouts.to_bootsel).await?;
    tracing::debug!("{} is in BOOTSEL: {bootsel}", follow.serial);
    let io = open(&bootsel).await.map_err(picoboot_err)?;
    let mut picoboot = ww_picoboot::Picoboot::new(io).await.map_err(picoboot_err)?;
    picoboot
        .flash(image, progress)
        .await
        .map_err(picoboot_err)?;
    // as `picotool load -x`: boot the image just written
    let base = image.segments.first().map(|s| s.addr).unwrap_or_default();
    picoboot
        .reboot2(Reboot2::FlashUpdate { base }, REBOOT_DELAY)
        .await
        .map_err(picoboot_err)?;
    drop(picoboot);
    Ok(follow.back_in_wire_weaver(bus, timeouts.to_app).await?)
}
