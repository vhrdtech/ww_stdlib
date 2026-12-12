# ww_firmware_info

Firmware information (name, version, git, build time, build id) and last reset record.

Read [the documentation page](../docs/ww_firmware_info.md) for how it works and how to use it.

Add it to a `Cargo.toml` with `ww_firmware_info = { git = "https://github.com/vhrdtech/ww_stdlib" }`. The crate is `no_std`; the default `std` feature is for hosts.
