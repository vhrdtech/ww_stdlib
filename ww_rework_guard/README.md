# ww_rework_guard

Device side of the rework guard: the boot check that reads the bench record and the allowance from flash.

Read [the documentation page](../docs/ww_board_info.md#the-rework-guard) for how it works and how to use it.

Add it to a `Cargo.toml` with `ww_rework_guard = { git = "https://github.com/vhrdtech/ww_stdlib" }`. The crate is `no_std`.
