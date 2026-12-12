# ww_block

Read, write and erase a block device (SD card, eMMC, flash) over WireWeaver, writes under a lease.

Read [the documentation page](../docs/ww_block.md) for how it works and how to use it.

Add it to a `Cargo.toml` with `ww_block = { git = "https://github.com/vhrdtech/ww_stdlib" }`. The crate is `no_std`; the default `std` feature is for hosts.
