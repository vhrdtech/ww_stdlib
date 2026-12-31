# ww_panel_kdl

Panels written as KDL (KDL Document Language) 2.0 text, read into the types of `ww_panel` and written back, with the line of each error.

Read [the documentation page](../docs/ww_panel.md) for the words and how to use them.

Add it to a `Cargo.toml` with `ww_panel_kdl = { git = "https://github.com/vhrdtech/ww_stdlib" }`, in `[build-dependencies]` for firmware. The crate needs `std` and never goes into a firmware.
