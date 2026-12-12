//! The `ww` commands of the WireWeaver standard library APIs: `board`, `counters`, `dfu` (with the RP and STM32
//! boot ROMs), `pins`, `report`, and what the device contract adds to `info` and `sync`. Each command registers
//! itself with [`wire_weaver_cli::registry`]; a binary that links this crate and `wire_weaver_cli` has them all.
#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "commands print their results until they return typed reports"
)]

mod board;
mod bootsel;
mod complete;
mod counters;
mod dfu;
mod dfu_client;
mod indication;
mod pins;
mod pins_tui;
mod report;
mod rework_check;
mod rom;
mod stm32dfu;

/// A command-line argument in whole milliseconds, as a duration.
fn parse_millis(arg: &str) -> Result<std::time::Duration, std::num::ParseIntError> {
    arg.parse().map(std::time::Duration::from_millis)
}

#[cfg(test)]
mod tests {
    use super::parse_millis;
    use std::time::Duration;

    #[test]
    fn millis_argument_is_a_duration() {
        assert_eq!(parse_millis("250"), Ok(Duration::from_millis(250)));
        assert!(parse_millis("1s").is_err(), "the unit is fixed: ms");
    }
}
