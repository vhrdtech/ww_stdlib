//! Live completion values of the standard library commands.

use clap_complete::CompletionCandidate;
use std::collections::BTreeMap;

/// Point names of the device `ww pins` would open (selection from env variables and ww.toml, flags aren't seen
/// here), with `group.*` for each group; empty when there's no single `PinDiag` to ask.
pub fn pin_points() -> Vec<CompletionCandidate> {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return vec![];
    };
    let points = rt.block_on(async {
        let selection = wire_weaver_cli::registry::selection_from_env().ok()?;
        let connect =
            wire_weaver_client::DynClient::from_config(selection.client_config()).connect();
        let device = tokio::time::timeout(std::time::Duration::from_secs(3), connect)
            .await
            .ok()?
            .ok()?;
        let mut pins = ww_pin_probe::device::DevicePins::find(&device, None).ok()?;
        let raw = pins.raw_points().await.ok();
        let _ = device.disconnect().asynch().await;
        Some(ww_pin_probe::device::Names::default().points(&raw?))
    });
    let points = points.unwrap_or_default();
    let mut out: Vec<CompletionCandidate> = points
        .iter()
        .map(|p| {
            let help = format!("P{}, {}", p.id, p.group);
            CompletionCandidate::new(&p.name).help(Some(help.into()))
        })
        .collect();
    let mut groups: BTreeMap<&str, usize> = BTreeMap::new();
    for p in &points {
        *groups.entry(&p.group).or_default() += 1;
    }
    for (group, n) in groups {
        let help = format!("all {n} points of {group}");
        out.push(CompletionCandidate::new(format!("{group}.*")).help(Some(help.into())));
    }
    out
}

/// Serial numbers of RP2040 / RP2350 boot ROMs in BOOTSEL mode (`ww dfu rp`) and of STM32 bootloaders in DFU mode
/// (`ww dfu stm32`) for `-s`; none on any error.
fn rom_serials() -> Vec<CompletionCandidate> {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return vec![];
    };
    let mut all = vec![];
    let stm32 = rt
        .block_on(ww_boot_rom::ww_stm32_dfu::usb::list())
        .unwrap_or_default();
    for d in stm32 {
        if let Some(serial) = d.serial_number() {
            let help = format!("{} (STM32 DFU)", d.product_string().unwrap_or("bootloader"));
            all.push(CompletionCandidate::new(serial).help(Some(help.into())));
        }
    }
    let bootsel = rt
        .block_on(ww_boot_rom::ww_picoboot::usb::list())
        .unwrap_or_default();
    for d in bootsel {
        if let Some(serial) = d.serial_number() {
            let help = format!("{} (BOOTSEL)", d.product_string().unwrap_or("boot ROM"));
            all.push(CompletionCandidate::new(serial).help(Some(help.into())));
        }
    }
    all
}

inventory::submit!(wire_weaver_cli::complete::SerialSource(rom_serials));

#[cfg(test)]
mod tests {
    use super::*;
    use wire_weaver_cli::complete::SerialSource;

    #[test]
    fn rom_serials_complete_dash_s() {
        let registered = inventory::iter::<SerialSource>()
            .any(|s| std::ptr::fn_addr_eq(s.0, rom_serials as fn() -> Vec<CompletionCandidate>));
        assert!(registered, "rom_serials is a SerialSource");
    }
}
