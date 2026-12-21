//! The `ww` commands of the WireWeaver standard library APIs: `board`, `counters`, `dfu` (with the RP and STM32
//! boot ROMs), `pins`, `report`, and what the device contract adds to `info` and `sync`. Each command registers
//! itself with [`wire_weaver_cli::registry`]; a binary that links this crate and `wire_weaver_cli` has them all.
//! It also opens `ww_can` CAN buses: a device serving `ww_can_bus::Can` as a CAN interface (`ww_can_bridge`).
#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "commands print their results until they return typed reports"
)]

mod board;
mod bootsel;
mod can;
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

/// The parser of a command-line argument in whole units of `unit` (`Duration::from_millis`, ...), as a duration.
fn duration_in(
    unit: fn(u64) -> std::time::Duration,
) -> impl Fn(&str) -> Result<std::time::Duration, std::num::ParseIntError> + Clone + Send + Sync + 'static
{
    move |arg| arg.parse().map(unit)
}

#[cfg(test)]
mod tests {
    use super::duration_in;
    use std::time::Duration;

    #[test]
    fn whole_units_argument_is_a_duration() {
        let millis = duration_in(Duration::from_millis);
        assert_eq!(millis("250"), Ok(Duration::from_millis(250)));
        assert!(millis("1s").is_err(), "the unit is fixed: ms");
        assert_eq!(
            duration_in(Duration::from_secs)("5"),
            Ok(Duration::from_secs(5))
        );
    }
}
