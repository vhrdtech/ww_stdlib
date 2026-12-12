//! Shared pieces for commands that read or write a board through its chip's boot ROM, straight through PICOBOOT
//! (RP2040 / RP2350 BOOTSEL) or DfuSe (the STM32 system bootloader): the [`RomFlash`] adapters over each
//! ([`PicobootRom`], [`DfuseRom`], used by `ww dfu rp flash`, `ww dfu stm32 flash`, `ww info` and `ww board rework
//! allow|disallow`), and finding and opening the one boot ROM device that matches a [Selection] (TOOL-30).

use anyhow::{Result, bail};
use ww_boot_rom::ww_picoboot::Picoboot;
use ww_boot_rom::ww_picoboot::usb::NusbIo as PicobootNusbIo;
use ww_boot_rom::ww_stm32_dfu::Dfuse;
use ww_boot_rom::ww_stm32_dfu::usb::{self as stm32_usb, NusbIo as DfuseNusbIo};
use ww_boot_rom::{Kind, Timeouts, open_retrying};
use ww_dfu::{Offers, Profile};
use ww_report::rework_check::{FlashOp, RomFlash};

use wire_weaver_cli::device::Selection;
use wire_weaver_cli::untrusted::escape;

/// Most of the flash the check reads looking for the table of the image in flash (RP: QSPI reads past the chip's
/// size wrap around, an erased 64 KiB ends the search sooner).
pub(crate) const RP_SCAN: u32 = 4 * 1024 * 1024;
/// Internal flash of an STM32, where the image and its table are.
pub(crate) const STM32_FLASH: u32 = 0x0800_0000;
/// Most of it the check reads looking for the table of the image in flash.
pub(crate) const STM32_SCAN: u32 = 2 * 1024 * 1024;
/// Flash program unit of the RP2040 / RP2350 boot ROM.
const RP_PAGE: u32 = 256;

/// Whether `BootTarget::Updater` takes a device with this update node to its chip's boot ROM. Only a node updated in
/// place by an updater of its own (`Profile::InPlace` offering `Stage` or `StageBulk`, modes 2 and 3) has another
/// updater; an A/B app that stages updates itself and a node that stages nothing (firmware the boot ROM writes in
/// place) both reboot into the boot ROM.
pub(crate) fn updater_is_boot_rom(profile: Profile, offers: Offers) -> bool {
    let own_updater = profile == Profile::InPlace && (offers.stage || offers.stage_bulk);
    !own_updater
}

/// [`RomFlash`] over PICOBOOT.
pub(crate) struct PicobootRom<'a>(pub(crate) &'a mut Picoboot<PicobootNusbIo>);

impl RomFlash for PicobootRom<'_> {
    async fn read(&mut self, addr: u32, len: u32) -> Result<Vec<u8>> {
        Ok(self.0.read(addr, len).await?)
    }

    async fn apply(&mut self, ops: &[FlashOp]) -> Result<()> {
        for op in ops {
            match op {
                FlashOp::Erase { from, to } => self.0.flash_erase(*from, to - from).await?,
                // whole 256-byte pages, the bytes around the write sent as 0xFF: NOR programming leaves them as
                // they are
                FlashOp::Write { offset, bytes } => {
                    let start = offset / RP_PAGE * RP_PAGE;
                    let end = (offset + bytes.len() as u32).div_ceil(RP_PAGE) * RP_PAGE;
                    let mut pages = vec![0xff; (end - start) as usize];
                    let at = (offset - start) as usize;
                    pages[at..at + bytes.len()].copy_from_slice(bytes);
                    self.0.write(start, &pages).await?;
                }
            }
        }
        Ok(())
    }
}

/// [`RomFlash`] over the STM32 ROM's DfuSe.
pub(crate) struct DfuseRom<'a>(pub(crate) &'a mut Dfuse<DfuseNusbIo>);

impl RomFlash for DfuseRom<'_> {
    async fn read(&mut self, addr: u32, len: u32) -> Result<Vec<u8>> {
        // past the end of the flash the ROM answers an error: read what there is
        let end = self
            .0
            .layout()
            .region_at(addr)
            .map_or(addr, |r| r.end().min(addr as u64 + len as u64) as u32);
        if end <= addr {
            return Ok(vec![]);
        }
        Ok(self
            .0
            .read(addr, (end - addr) as usize, &mut |_| {})
            .await?)
    }

    async fn apply(&mut self, ops: &[FlashOp]) -> Result<()> {
        for op in ops {
            match op {
                FlashOp::Erase { from, to } => {
                    let mut at = *from;
                    while at < *to {
                        let (start, size, _) = self.0.layout().sector_at(at).ok_or_else(|| {
                            anyhow::anyhow!("{at:#010x} is outside the bootloader's flash")
                        })?;
                        self.0.erase_sector(start).await?;
                        at = start + size;
                    }
                }
                FlashOp::Write { offset, bytes } => {
                    self.0.write(*offset, bytes, &mut |_| {}).await?;
                }
            }
        }
        Ok(())
    }
}

/// A boot ROM device found matching a [Selection], with enough to open it again (TOOL-30: `ww info`, `ww board
/// rework allow|disallow`).
pub(crate) enum RomTarget {
    Rp { serial: String },
    Stm32 { serial: String },
}

/// The one boot ROM device (BOOTSEL or STM32 DFU) matching `selection`; `None` when none do (a running WireWeaver
/// device, or nothing at all, isn't an error here: the caller falls back to its own path).
pub(crate) async fn find_rom(selection: &Selection) -> Result<Option<RomTarget>> {
    let config = selection.client_config();
    let devices = wire_weaver_client::list_all_usb_devices()
        .await
        .unwrap_or_default();
    let matching: Vec<_> = devices
        .iter()
        .filter(|i| matches!(Kind::of(i), Kind::RpBootsel | Kind::Stm32Dfu))
        .filter(|i| config.matches(i))
        .collect();
    match matching.as_slice() {
        [] => Ok(None),
        [one] => {
            let serial = one.serials.first().cloned().unwrap_or_default();
            Ok(Some(match Kind::of(one) {
                Kind::RpBootsel => RomTarget::Rp { serial },
                Kind::Stm32Dfu => RomTarget::Stm32 { serial },
                _ => unreachable!("filtered to RpBootsel/Stm32Dfu above"),
            }))
        }
        many => bail!(
            "{} boot ROM devices match, choose one with --serial: {}",
            many.len(),
            many.iter()
                .map(|i| escape(i.serials.first().map_or("?", String::as_str)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Open PICOBOOT by the exact serial [`find_rom`] gave.
pub(crate) async fn open_rp(serial: &str) -> Result<Picoboot<PicobootNusbIo>> {
    let devices = ww_boot_rom::ww_picoboot::usb::list().await?;
    let info = devices
        .into_iter()
        .find(|d| {
            d.serial_number()
                .is_some_and(|s| s.eq_ignore_ascii_case(serial))
        })
        .ok_or_else(|| anyhow::anyhow!("{} is no longer in BOOTSEL", escape(serial)))?;
    open_picoboot(&info).await
}

/// Open PICOBOOT on a listed boot ROM, retried briefly: it can be listed before the host's USB stack lets it be
/// opened (udev still setting its permissions right after the reboot into BOOTSEL).
pub(crate) async fn open_picoboot(info: &nusb::DeviceInfo) -> Result<Picoboot<PicobootNusbIo>> {
    let io = open_retrying(
        async || PicobootNusbIo::open(info).await,
        Timeouts::default().open,
    )
    .await?;
    Ok(Picoboot::new(io).await?)
}

/// Open the STM32 system bootloader's DFU interface by the exact serial [`find_rom`] gave, retried briefly: it can be
/// listed before the host's USB stack lets it be opened.
pub(crate) async fn open_stm32(serial: &str) -> Result<Dfuse<DfuseNusbIo>> {
    let info = stm32_usb::find(Some(serial)).await?;
    let io = open_retrying(
        async || DfuseNusbIo::open(&info, 0).await,
        Timeouts::default().open,
    )
    .await?;
    Ok(Dfuse::new(io)?)
}

/// An address on the command line: decimal, or hex after `0x`.
pub(crate) fn parse_addr(s: &str) -> Result<u32, String> {
    let r = match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => s.parse(),
    };
    r.map_err(|e| e.to_string())
}

/// Prints one line per boot ROM device found, or `none_found` on stderr when there is none.
pub(crate) fn print_devices(devices: Vec<nusb::DeviceInfo>, none_found: &str) {
    if devices.is_empty() {
        eprintln!("{none_found}");
    }
    for d in devices {
        println!(
            "usb {}-{} {:04x}:{:04x} \"{}\" serial={}",
            d.bus_id(),
            d.port_chain()
                .iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join("."),
            d.vendor_id(),
            d.product_id(),
            escape(d.product_string().unwrap_or_default()),
            escape(d.serial_number().unwrap_or_default()),
        );
    }
}

/// A spinner on stderr while waiting for a device; hidden when stderr is not a terminal.
pub(crate) fn spinner(msg: String) -> indicatif::ProgressBar {
    let s = indicatif::ProgressBar::new_spinner().with_message(msg);
    if console::Term::stderr().is_term() {
        s.enable_steady_tick(core::time::Duration::from_millis(100));
    } else {
        s.set_draw_target(indicatif::ProgressDrawTarget::hidden());
    }
    s
}

#[cfg(test)]
mod tests {
    use super::updater_is_boot_rom;
    use ww_dfu::{Offers, Profile, SlotSwitch};

    /// How the device takes an image: no staging, `Stage` or `StageBulk`.
    #[derive(Clone, Copy, PartialEq)]
    enum Staging {
        None,
        Stage,
        Bulk,
    }

    fn offers(staging: Staging) -> Offers {
        Offers {
            boot_control: true,
            inventory: staging != Staging::None,
            stage: staging == Staging::Stage,
            stage_bulk: staging == Staging::Bulk,
        }
    }

    #[test]
    fn in_place_with_staging_has_its_own_updater() {
        assert!(!updater_is_boot_rom(
            Profile::InPlace,
            offers(Staging::Stage)
        ));
        assert!(!updater_is_boot_rom(
            Profile::InPlace,
            offers(Staging::Bulk)
        ));
    }

    #[test]
    fn in_place_without_staging_is_written_by_the_boot_rom() {
        assert!(updater_is_boot_rom(Profile::InPlace, offers(Staging::None)));
    }

    #[test]
    fn a_b_reboots_into_the_boot_rom() {
        assert!(updater_is_boot_rom(
            Profile::AB(SlotSwitch::Remap),
            offers(Staging::Stage)
        ));
        assert!(updater_is_boot_rom(
            Profile::AB(SlotSwitch::Copy),
            offers(Staging::None)
        ));
    }
}
