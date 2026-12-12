# ww_pin_diag

Raw access to a board's digital points for bring-up and production tests: shorts, pulls, connectivity.

Read [the documentation page](../docs/ww_pin_diag.md) for how it works and how to use it.

Add it to a `Cargo.toml` with `ww_pin_diag = { git = "https://github.com/vhrdtech/ww_stdlib" }`. The crate is `no_std`; the default `std` feature is for hosts.
