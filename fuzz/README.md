# fuzz

The fuzz targets of this repository, a workspace of its own for `cargo-fuzz`.

| Target | What it feeds |
| --- | --- |
| `panel-bytes` | `ww_panel`: any bytes to the check and to both walks of the reader, which must agree |
| `panel-text` | `ww_panel_kdl`: any text to the parser; a panel it reads is written and read back unchanged |

`just test-fuzz-smoke` replays the seeds in `seeds/` and inputs from a fixed-seed generator on stable Rust; `just test`
calls it. `just fuzz panel-bytes` and `just fuzz panel-text` fuzz without an end, on nightly.
