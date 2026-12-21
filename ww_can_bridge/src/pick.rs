//! Which USB device a `ww_can` bus name without a serial means: the only one that serves `ww_can_bus`.

use anyhow::{Result, bail};
use wire_weaver_client::{ApiInfo, DeviceInfo};
use ww_snapshots::Resolver;
use ww_version::{FullVersionOwned, VersionOwned};

use crate::PREFIX;
use crate::channel::CRATE;

/// Whether a device's API uses `ww_can_bus`, from its snapshot; `None` when no snapshot of it is found.
pub(crate) fn serves_can(resolver: &Resolver, api: &ApiInfo) -> Option<bool> {
    let number = |n: u64| u32::try_from(n).ok();
    let version = VersionOwned::new(
        number(api.version.major)?,
        number(api.version.minor)?,
        number(api.version.patch)?,
    );
    let bundle = resolver.snapshot(&FullVersionOwned::new(api.gid.clone(), version))?;
    let root = bundle.crate_version(bundle.root.crate_idx.0).ok()?;
    Some(root.crate_id == CRATE || bundle.ext_crates.iter().any(|c| c.crate_id == CRATE))
}

/// The serial number of the one device of `devices` that serves `ww_can_bus` by `serves`, for the bus name `name`
/// that has none.
///
/// # Errors
///
/// None serves it, or several may (a device whose API isn't known may): the error names each with the bus name to
/// type.
pub(crate) fn pick(
    devices: &[DeviceInfo],
    serves: impl Fn(&ApiInfo) -> Option<bool>,
    name: &str,
) -> Result<String> {
    let mut known = vec![];
    let mut unknown = vec![];
    for device in devices {
        match device.api.as_ref().map(&serves) {
            Some(Some(true)) => known.push(device),
            Some(None) => unknown.push(device),
            Some(Some(false)) | None => {}
        }
    }
    match (known.as_slice(), unknown.as_slice()) {
        ([], []) => bail!(
            "no USB device serves ww_can_bus ({} WireWeaver device{} found)",
            devices.len(),
            if devices.len() == 1 { "" } else { "s" }
        ),
        ([one], []) => match one.serials.first() {
            Some(serial) => Ok(serial.clone()),
            None => bail!(
                "the USB device serving ww_can_bus, {}, has no serial number",
                one.location
            ),
        },
        _ => {
            let rest = name.strip_prefix(PREFIX).unwrap_or(name);
            let line = |device: &DeviceInfo, note: &str| {
                let named = match device.serials.first() {
                    Some(serial) => format!("{PREFIX}:{serial}{rest}"),
                    None => "(no serial number)".to_owned(),
                };
                format!(
                    "\n  {named}  {} at {}{note}",
                    device.product, device.location
                )
            };
            let lines: String = known
                .iter()
                .map(|d| line(d, ""))
                .chain(
                    unknown
                        .iter()
                        .map(|d| line(d, ", its API snapshot not found")),
                )
                .collect();
            bail!(
                "{} USB devices may serve ww_can_bus; name one:{lines}",
                known.len() + unknown.len()
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(product: &str, serial: &str, gid: &str) -> DeviceInfo {
        DeviceInfo {
            location: format!("usb 003-{serial}"),
            manufacturer: String::new(),
            product: product.into(),
            serials: vec![serial.into()],
            user_label: String::new(),
            api: Some(ApiInfo {
                gid: gid.into(),
                version: "0.1.0".parse().expect("a version"),
                signature: ww_version::ApiHashOwned { hash: Vec::new() },
                short_name: None,
            }),
            usb: None,
        }
    }

    /// A bridge and a dongle serve `ww_can_bus`, a logger doesn't, a probe's API is unknown.
    fn serves(api: &ApiInfo) -> Option<bool> {
        match api.gid.as_str() {
            "bridge_api" | "dongle_api" => Some(true),
            "logger_api" => Some(false),
            _ => None,
        }
    }

    #[test]
    fn the_only_device_serving_ww_can_bus_is_picked() {
        let devices = [
            device("Logger", "L1", "logger_api"),
            device("Bridge", "B1", "bridge_api"),
            device("Logger", "L2", "logger_api"),
        ];
        assert_eq!(pick(&devices, serves, "ww_can@1M").unwrap(), "B1");
    }

    #[test]
    fn several_are_named_with_the_bus_name_to_type() {
        let devices = [
            device("Logger", "L1", "logger_api"),
            device("Bridge", "B1", "bridge_api"),
            device("Probe", "P1", "probe_api"),
            device("Dongle", "D1", "dongle_api"),
        ];
        let error = pick(&devices, serves, "ww_can#1@1M/5M")
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            "3 USB devices may serve ww_can_bus; name one:\
             \n  ww_can:B1#1@1M/5M  Bridge at usb 003-B1\
             \n  ww_can:D1#1@1M/5M  Dongle at usb 003-D1\
             \n  ww_can:P1#1@1M/5M  Probe at usb 003-P1, its API snapshot not found"
        );
    }

    #[test]
    fn none_serving_says_so() {
        let devices = [device("Logger", "L1", "logger_api")];
        let error = pick(&devices, serves, "ww_can@1M").unwrap_err().to_string();
        assert_eq!(
            error,
            "no USB device serves ww_can_bus (1 WireWeaver device found)"
        );
    }
}
