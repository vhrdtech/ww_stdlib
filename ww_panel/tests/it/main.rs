//! `ww_panel`: the check with every limit, the reader, and readers older than the panel.

#![expect(
    clippy::unwrap_used,
    reason = "helpers of a test unwrap as the test does: a failure is the finding"
)]

mod build;
mod limits;
mod live;
mod newer;
mod place;
mod untrusted;
mod walks;
