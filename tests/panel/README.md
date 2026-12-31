# panel

`ww_panel` end to end: a mock device that serves two panels with live values, and one that serves descriptions alone.

Its API root is [`panel_api`](../panel_api/README.md). The build script compiles the panels in `panels/`
with `ww_panel_kdl`.

Run: `cargo nextest run -p panel`
