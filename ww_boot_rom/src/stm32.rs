//! Updates in the STM32 system bootloader (ROM DFU, DfuSe, AN2606).

use wire_weaver_client::DeviceInfo;
use wire_weaver_client::follow::{Bus, Follow, UsbBus};
use ww_stm32_dfu::{DfuIo, Dfuse, FlashOptions, Image, Progress};

use crate::{Timeouts, UpdateError, back_in_stm32_dfu, open_retrying};

/// [`stm32_dfu_update_with`] on real USB devices: write `image`, then jump to `leave_addr` (the start of the first
/// memory region, flash, when `None`).
pub async fn stm32_dfu_update(
    serial: &str,
    image: &Image,
    leave_addr: Option<u32>,
    progress: &mut impl Progress,
) -> Result<DeviceInfo, UpdateError> {
    stm32_dfu_update_with(
        &Follow::new(serial),
        &mut UsbBus,
        async |info: &DeviceInfo| {
            let serial = info.serials.first().cloned().unwrap_or_default();
            ww_stm32_dfu::usb::NusbIo::open_by_serial(&serial, 0).await
        },
        image,
        leave_addr,
        progress,
        Timeouts::default(),
    )
    .await
}

/// The second half of an update in the STM32 system bootloader (ROM DFU, AN2606), after the firmware was asked to
/// reboot into it: wait for the bootloader with the same serial number, `open` its DFU interface, erase and write
/// `image` and verify it, leave DFU by jumping to `leave_addr` (the start of the first memory region when `None`),
/// wait for the firmware to come back. Returns the device as it came back, connect to it by its serial number.
///
/// `open` is called again for [`Timeouts::open`] when it fails: the bootloader can be listed before it can be opened.
pub async fn stm32_dfu_update_with<I: DfuIo>(
    follow: &Follow,
    bus: &mut impl Bus,
    open: impl AsyncFn(&DeviceInfo) -> Result<I, ww_stm32_dfu::Error>,
    image: &Image,
    leave_addr: Option<u32>,
    progress: &mut impl Progress,
    timeouts: Timeouts,
) -> Result<DeviceInfo, UpdateError> {
    let dfu_err = |source| UpdateError::Stm32Dfu {
        serial: follow.serial.clone(),
        source,
    };
    let rom = back_in_stm32_dfu(follow, bus, timeouts.to_bootsel).await?;
    tracing::debug!("{} is in the STM32 DFU bootloader: {rom}", follow.serial);
    let io = open_retrying(async || open(&rom).await, timeouts.open)
        .await
        .map_err(dfu_err)?;
    let mut dfu = Dfuse::new(io).map_err(dfu_err)?;
    dfu.flash(image, &FlashOptions::default(), progress)
        .await
        .map_err(dfu_err)?;
    let leave_addr = leave_addr.unwrap_or_else(|| dfu.layout().regions[0].start);
    dfu.leave(leave_addr).await.map_err(dfu_err)?;
    drop(dfu);
    Ok(follow.back_in_wire_weaver(bus, timeouts.to_app).await?)
}
