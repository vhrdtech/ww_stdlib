//! `ww_panel_kdl`: panels to bytes and back, and errors that name their line.

#![expect(
    clippy::unwrap_used,
    reason = "helpers of a test unwrap as the test does: a failure is the finding"
)]

mod build_script;
mod errors;
mod limits;
mod round_trip;
