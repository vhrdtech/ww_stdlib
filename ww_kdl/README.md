# ww_kdl

KDL (KDL Document Language) 2.0 documents read strictly: numbers with units, limits, and errors that name their line and column.

A crate with a document format of its own reads and writes it with this one, as `ww_panel_kdl` does for panels. Read [the documentation page](../docs/ww_panel.md#other-documents) for how.

Add it to a `Cargo.toml` with `ww_kdl = { git = "https://github.com/vhrdtech/ww_stdlib" }`. The crate needs `std`.
