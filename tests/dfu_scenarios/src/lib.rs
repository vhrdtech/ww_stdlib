//! `ww_dfu` scenarios end to end, see `docs/std_library/ww_dfu.md`.
#![expect(
    clippy::missing_panics_doc,
    reason = "a test fixture: its functions panic as a test does, and only its own scenarios call them"
)]
pub mod device;
pub mod firmware;
pub mod flash;
pub mod host;
pub mod node;
pub mod plan;
pub mod record;

#[cfg(test)]
mod scenarios;
