# ww_counters

The device's cnt counters over WireWeaver: raw buffer words, decoded on the host with the ELF.

Read [the documentation page](../docs/ww_counters.md) for how it works and how to use it.

Add it to a `Cargo.toml` with `ww_counters = { git = "https://github.com/vhrdtech/ww_stdlib" }`. The crate is `no_std`; the default `std` feature is for hosts.
