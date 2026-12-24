//! The USB devices `ww_can` bus names open: which serve `ww_can_bus`, how each is named and which one a name means.

use anyhow::{Result, bail};
use wire_weaver_client::can::{AdapterName, AdapterRate, AdapterState, CanAdapter};
use wire_weaver_client::device_list::{DeviceList, DeviceState, ListedDevice};
use wire_weaver_client::holders::Mode;
use wire_weaver_client::{ApiInfo, DeviceInfo, load_by_hash};
use ww_report::path::find_all_trait_arrays;
use ww_snapshots::Resolver;
use ww_version::{ApiHashOwned, ApiHashPairOwned, FullVersionOwned, VersionOwned};

use crate::PREFIX;
use crate::channel::{CRATE, TRAIT};

/// Whether a device serves `ww_can_bus`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Serves {
    No,
    /// One `Can`
    Once,
    /// An array of `Can`: more than one channel
    Array,
}

/// How a device's API serves `ww_can_bus`: from its introspection data by the hash it reports, which is known once
/// the device was connected to, else from the snapshot of its version; `None` when `resolver` has neither.
pub(crate) fn serves_can(resolver: &Resolver, api: &ApiInfo) -> Option<Serves> {
    let hash = ApiHashPairOwned {
        no_docs: api.signature.clone(),
        with_docs: ApiHashOwned { hash: Vec::new() },
    };
    let cached = load_by_hash(resolver, &hash);
    let bundle = if let Some(bundle) = &cached {
        bundle
    } else {
        let number = |n: u64| u32::try_from(n).ok();
        let version = VersionOwned::new(
            number(api.version.major)?,
            number(api.version.minor)?,
            number(api.version.patch)?,
        );
        resolver.snapshot(&FullVersionOwned::new(api.gid.clone(), version))?
    };
    let root = bundle.crate_version(bundle.root.crate_idx.0).ok()?;
    let uses_can = root.crate_id == CRATE || bundle.ext_crates.iter().any(|c| c.crate_id == CRATE);
    Some(match uses_can {
        false => Serves::No,
        true if find_all_trait_arrays(bundle, CRATE, TRAIT).is_empty() => Serves::Once,
        true => Serves::Array,
    })
}

/// The serial number of the device of `devices` that `adapter` names: by serial number or user label, or the only
/// one that serves `ww_can_bus` by `serves`.
///
/// # Errors
///
/// None, or several, match: the error says why, the caller lists the names there are.
pub(crate) fn pick(
    devices: &[DeviceInfo],
    serves: impl Fn(&ApiInfo) -> Option<Serves>,
    adapter: &AdapterName,
) -> Result<String> {
    let known = |d: &DeviceInfo| d.api.as_ref().map(&serves);
    let may_serve: Vec<&DeviceInfo> = devices
        .iter()
        .filter(|d| known(d).is_some_and(|serves| serves != Some(Serves::No)))
        .collect();
    let device = if let Some(wanted) = &adapter.serial {
        if devices.iter().any(|d| has_serial(d, wanted)) {
            return Ok(wanted.clone());
        }
        let labelled = may_serve.iter().filter(|d| same(&d.user_label, wanted));
        match labelled.collect::<Vec<_>>().as_slice() {
            [] => bail!("no device serving ww_can_bus has the serial number or label '{wanted}'"),
            [device] => **device,
            more => bail!(
                "{} devices have the label '{wanted}', name one by its serial number",
                more.len()
            ),
        }
    } else {
        match may_serve.as_slice() {
            [] => bail!("no USB device serves ww_can_bus"),
            [device] if known(device) == Some(None) => {
                bail!("it is not known whether the one USB device there serves ww_can_bus")
            }
            [device] => *device,
            more => bail!("{} USB devices may serve ww_can_bus, name one", more.len()),
        }
    };
    match device.serials.first() {
        Some(serial) => Ok(serial.clone()),
        None => bail!("the device has no serial number"),
    }
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn has_serial(device: &DeviceInfo, serial: &str) -> bool {
    device.serials.iter().any(|s| same(s, serial))
}

/// The USB devices of this PC that serve `ww_can_bus`, or may, as adapters; opens none and asks no other program.
///
/// # Errors
///
/// The OS can't enumerate USB devices.
pub(crate) async fn list() -> Result<Vec<CanAdapter>> {
    // who holds a device is in its lock file: a hub that lists adapters itself must not wait on its own answer
    let sources = DeviceList::new().no_hub().no_rtt().no_in_process();
    let devices = sources.list().await?;
    // from what this PC has: a listing never waits for the network
    let resolver = Resolver::local();
    Ok(adapters(&devices, |api| serves_can(resolver, api)))
}

fn adapters(
    devices: &[ListedDevice],
    serves: impl Fn(&ApiInfo) -> Option<Serves>,
) -> Vec<CanAdapter> {
    let rows: Vec<(&ListedDevice, Option<Serves>)> = devices
        .iter()
        .filter_map(|d| Some((d, serves(d.info.api.as_ref()?))))
        .filter(|(_, serves)| *serves != Some(Serves::No))
        .collect();
    let only = rows.len() == 1;
    rows.iter()
        .map(|(device, serves)| {
            let info = &device.info;
            let name = match info.serials.first() {
                Some(serial) => format!("{PREFIX}:{serial}"),
                None => PREFIX.to_owned(),
            };
            let label_is_taken = |d: &&(&ListedDevice, Option<Serves>)| {
                same(&d.0.info.user_label, &info.user_label)
                    || has_serial(&d.0.info, &info.user_label)
            };
            let short = if only && serves.is_some() {
                Some(PREFIX.to_owned())
            } else {
                let unique = rows.iter().filter(label_is_taken).count() == 1;
                label_name(&info.user_label).filter(|_| unique)
            };
            let state = state(device, *serves);
            let adapter = CanAdapter::new(name, AdapterRate::InName, state)
                .short(short.filter(|_| !info.serials.is_empty()))
                .product(info.product.as_str())
                .label(info.user_label.as_str());
            match serves {
                Some(Serves::Array) => adapter.with_more_channels(),
                _ => adapter,
            }
        })
        .collect()
}

/// `ww_can:LABEL`, when the label reads back from a bus name as it is and needs no quotes in a shell.
fn label_name(label: &str) -> Option<String> {
    let name = format!("{PREFIX}:{label}");
    let parsed = AdapterName::parse(PREFIX, &format!("{name}@1M")).ok()?;
    let plain = label
        .chars()
        .all(|c| c.is_alphanumeric() || "_-.".contains(c));
    (plain && parsed.serial.as_deref() == Some(label)).then_some(name)
}

fn state(device: &ListedDevice, serves: Option<Serves>) -> AdapterState {
    let Some(serial) = device.info.serials.first() else {
        return AdapterState::Blocked("it has no serial number to name it by".to_owned());
    };
    match &device.state {
        DeviceState::Held(holder) if holder.mode == Mode::Direct => {
            AdapterState::Blocked(format!("held by {} (pid {})", holder.program, holder.pid))
        }
        _ if serves.is_none() => AdapterState::Unsure(format!(
            "API not known here, 'ww introspect -s {serial}' reads it from the device"
        )),
        DeviceState::Held(_) => AdapterState::Opens("open in the hub".to_owned()),
        _ => AdapterState::Opens("free".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wire_weaver_client::device_list::{Reach, Transport};
    use wire_weaver_client::holders::Holder;

    fn device(product: &str, serial: &str, label: &str, gid: &str) -> DeviceInfo {
        DeviceInfo {
            location: format!("usb 003-{serial}"),
            manufacturer: String::new(),
            product: product.into(),
            serials: vec![serial.into()],
            user_label: label.into(),
            api: Some(ApiInfo {
                gid: gid.into(),
                version: "0.1.0".parse().expect("a version"),
                signature: ApiHashOwned { hash: Vec::new() },
                short_name: None,
                board: None,
            }),
            usb: None,
        }
    }

    fn logger() -> DeviceInfo {
        device("Logger", "L1", "", "logger_api")
    }

    fn bridge() -> DeviceInfo {
        device("Bridge", "B1", "Left", "bridge_api")
    }

    fn dongle() -> DeviceInfo {
        device("Dongle", "D1", "right arm", "dongle_api")
    }

    fn probe() -> DeviceInfo {
        device("Probe", "P1", "", "probe_api")
    }

    /// A bridge serves two channels, a dongle one, a logger none, a probe's API is unknown.
    fn serves(api: &ApiInfo) -> Option<Serves> {
        match api.gid.as_str() {
            "bridge_api" => Some(Serves::Array),
            "dongle_api" => Some(Serves::Once),
            "logger_api" => Some(Serves::No),
            _ => None,
        }
    }

    fn picked(devices: &[DeviceInfo], name: &str) -> Result<String, String> {
        let adapter = AdapterName::parse(PREFIX, name).expect("a ww_can bus name");
        pick(devices, serves, &adapter).map_err(|e| e.to_string())
    }

    fn listed(devices: Vec<DeviceInfo>) -> Vec<ListedDevice> {
        let listed = |info: DeviceInfo| ListedDevice {
            key: format!("usb:c0de:cafe:{}", info.serials.concat()),
            transport: Transport::Usb,
            reach: Reach::Direct,
            state: DeviceState::Present,
            tunnels: 0,
            info,
            urls: Vec::new(),
        };
        devices.into_iter().map(listed).collect()
    }

    /// Reading a device's introspection data once is enough, no snapshot of its version is needed.
    #[test]
    fn a_device_introspected_once_is_known() {
        let home = std::env::temp_dir().join(format!("ww_can_bridge_{}", std::process::id()));
        let resolver = Resolver::new().with_cache(&home);
        let bundle = ww_can_bus::SNAPSHOT_BUNDLE;
        let signature = ApiHashOwned {
            hash: ww_snapshots::bundles::hash_of(bundle).to_vec(),
        };
        let mut api = bridge().api.expect("an API");
        api.signature = signature.clone();
        assert_eq!(serves_can(&resolver, &api), None);

        let hash = ApiHashPairOwned {
            no_docs: signature,
            with_docs: ApiHashOwned { hash: Vec::new() },
        };
        wire_weaver_client::cache_introspection(&resolver, bundle, &hash).expect("cached");
        let serves = serves_can(&resolver, &api);
        std::fs::remove_dir_all(&home).expect("the cache is removed");
        // a `CanGroup` has an array of `Can`
        assert_eq!(serves, Some(Serves::Array));
    }

    fn holder(mode: Mode) -> DeviceState {
        DeviceState::Held(Box::new(Holder {
            pid: 42,
            program: "b135b".into(),
            exe: String::new(),
            mode,
            since: std::time::UNIX_EPOCH,
            ww_version: String::new(),
            kind: String::new(),
            user: String::new(),
            host: String::new(),
            label: String::new(),
            purpose: String::new(),
            instance_id: 0,
            handover: String::new(),
        }))
    }

    #[test]
    fn the_only_device_serving_ww_can_bus_is_picked() {
        let devices = [logger(), bridge()];
        assert_eq!(picked(&devices, "ww_can@1M").as_deref(), Ok("B1"));
    }

    #[test]
    fn a_serial_or_a_label_picks_a_device() {
        let devices = [logger(), bridge(), dongle(), probe()];
        for (name, serial) in [
            ("ww_can:b1#1@1M", "b1"),
            ("ww_can:left#1@1M/5M", "B1"),
            ("ww_can:Right Arm@500k", "D1"),
            // by serial number also what isn't known to serve it
            ("ww_can:P1@500k", "P1"),
        ] {
            assert_eq!(picked(&devices, name).as_deref(), Ok(serial), "{name}");
        }
    }

    #[test]
    fn a_serial_goes_before_the_same_label() {
        let relabelled = device("Dongle", "D1", "B1", "dongle_api");
        assert_eq!(
            picked(&[relabelled, bridge()], "ww_can:B1@1M").as_deref(),
            Ok("B1")
        );
    }

    #[test]
    fn a_name_of_none_or_several_says_why() {
        let twin = device("Bridge", "B2", "left", "bridge_api");
        for (devices, name, error) in [
            (
                vec![logger()],
                "ww_can@1M",
                "no USB device serves ww_can_bus",
            ),
            (
                vec![bridge(), dongle(), probe()],
                "ww_can@1M",
                "3 USB devices may serve ww_can_bus, name one",
            ),
            (
                vec![probe()],
                "ww_can@1M",
                "it is not known whether the one USB device there serves ww_can_bus",
            ),
            (
                vec![bridge()],
                "ww_can:B9@1M",
                "no device serving ww_can_bus has the serial number or label 'B9'",
            ),
            (
                vec![bridge(), twin],
                "ww_can:left@1M",
                "2 devices have the label 'left', name one by its serial number",
            ),
        ] {
            assert_eq!(picked(&devices, name), Err(error.to_owned()));
        }
    }

    #[test]
    fn adapters_are_the_devices_that_may_serve_ww_can_bus() {
        let rows = adapters(&listed(vec![logger(), bridge(), dongle(), probe()]), serves);
        let free = || AdapterState::Opens("free".into());
        let named = |name: &str, state| CanAdapter::new(name, AdapterRate::InName, state);
        let unknown = "API not known here, 'ww introspect -s P1' reads it from the device";
        assert_eq!(
            rows,
            [
                named("ww_can:B1", free())
                    .short(Some("ww_can:Left".into()))
                    .product("Bridge")
                    .label("Left")
                    .with_more_channels(),
                // a label with a space opens it, quoted, and is no shorter name
                named("ww_can:D1", free())
                    .product("Dongle")
                    .label("right arm"),
                named("ww_can:P1", AdapterState::Unsure(unknown.into())).product("Probe"),
            ]
        );
    }

    /// Every short name offered opens the device it is shown for.
    #[test]
    fn a_short_name_picks_its_device() {
        let twins = || {
            vec![
                device("Bridge", "B1", "left", "bridge_api"),
                device("Bridge", "B2", "Left", "bridge_api"),
                device("Bridge", "B3", "B1", "bridge_api"),
                device("Bridge", "B4", "#1", "bridge_api"),
                device("Bridge", "B5", "mid", "bridge_api"),
            ]
        };
        for devices in [vec![bridge(), logger()], twins()] {
            for row in adapters(&listed(devices.clone()), serves) {
                let Some(short) = row.short else { continue };
                let serial = picked(&devices, &format!("{short}@1M"));
                assert_eq!(serial.map(|s| format!("{PREFIX}:{s}")), Ok(row.name));
            }
        }
        let shorts: Vec<_> = adapters(&listed(twins()), serves)
            .into_iter()
            .filter_map(|a| a.short)
            .collect();
        assert_eq!(shorts, ["ww_can:mid"]);
    }

    #[test]
    fn a_held_device_says_by_whom() {
        let state_of = |state| {
            let mut devices = listed(vec![bridge()]);
            for device in &mut devices {
                device.state = DeviceState::clone(&state);
            }
            adapters(&devices, serves).remove(0).state
        };
        assert_eq!(
            state_of(holder(Mode::Direct)),
            AdapterState::Blocked("held by b135b (pid 42)".into())
        );
        assert_eq!(
            state_of(holder(Mode::Hub)),
            AdapterState::Opens("open in the hub".into())
        );
    }
}
