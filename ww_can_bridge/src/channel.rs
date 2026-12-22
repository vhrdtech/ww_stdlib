//! Where a device serves `ww_can_bus::Can`: once, or as an array of channels.

use anyhow::{Result, bail};
use wire_weaver::shrink_wrap::UNib32;
use wire_weaver_client::DynClient;
use wire_weaver_client::ww_client_server::ResourceIndex;
use ww_report::path::{TraitAt, find_all_trait_arrays, find_all_traits};

pub(crate) const CRATE: &str = "ww_can_bus";
pub(crate) const TRAIT: &str = "Can";

/// The channel `channel` of the device's `Can`: an index into its only array of `Can`, or its only `Can` (channel 0
/// or none).
pub(crate) fn find(device: &DynClient, channel: Option<u32>) -> Result<TraitAt> {
    let Some(bundle) = device.device_introspect() else {
        bail!("no introspection data from the device, needed to find ww_can_bus::Can in its API");
    };
    let bundle = &bundle.api_bundle;
    check_wire(bundle)?;
    let arrays = find_all_trait_arrays(bundle, CRATE, TRAIT);
    let singles = find_all_traits(bundle, CRATE, TRAIT);
    match (arrays.as_slice(), singles.as_slice()) {
        ([], []) => bail!("the device doesn't serve ww_can_bus::Can"),
        ([array], []) => {
            let index = channel.unwrap_or(0);
            let mut path = array.path.clone();
            path.push(ResourceIndex::new(UNib32(index)));
            Ok(TraitAt {
                path,
                name: format!("{}[{index}]", array.name),
            })
        }
        ([], [single]) => match channel {
            None | Some(0) => Ok(single.clone()),
            Some(channel) => bail!(
                "the device serves ww_can_bus::Can once, at {}: no channel {channel}",
                shown(single)
            ),
        },
        _ => {
            let names: Vec<String> = arrays
                .iter()
                .map(|a| format!("{}[]", a.name))
                .chain(singles.iter().map(|s| shown(s).to_owned()))
                .collect();
            bail!(
                "the device serves ww_can_bus::Can at {}: a bus name picks a channel of one array only",
                names.join(", ")
            )
        }
    }
}

/// `(root)` for the API root itself.
fn shown(at: &TraitAt) -> &str {
    if at.name.is_empty() {
        "(root)"
    } else {
        &at.name
    }
}

/// The device's `ww_can_bus` is on this crate's wire line: its types decode the same.
fn check_wire(bundle: &wire_weaver_client::ww_self::ApiBundleOwned) -> Result<()> {
    let Some(index) = bundle.ext_crates.iter().position(|c| c.crate_id == CRATE) else {
        bail!("the device doesn't serve ww_can_bus::Can");
    };
    let index = u32::try_from(index).expect("a bundle has fewer than 2^32 crates");
    match bundle.crate_wire(index) {
        Some(wire) if !wire.same_line(&ww_can_bus::WIRE) => bail!(
            "the device's ww_can_bus is on wire line {}, this host's on {}",
            wire.line.0,
            ww_can_bus::WIRE.line.0
        ),
        _ => Ok(()),
    }
}
