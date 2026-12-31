//! The levels of each version of the bench, as its generated server has them.
#![expect(dead_code, reason = "the servers are only asked for their levels")]

use wire_weaver::lifecycle::{Gate, Level, Levels};
use wire_weaver::prelude::*;
use ww_client_server::ResourceIndex;

static GATE: Gate = Gate::new();

/// A server of the root `$root` that is only asked for its levels.
macro_rules! version {
    ($(#[$lint:meta])* $name:ident, $module:ident, $root:ident, [$($omit:tt),*], { $($handlers:tt)* }) => {
        struct $name {
            motor_enabled: bool,
            fan_enabled: bool,
            supply_voltage: [lifecycle_api::Voltage; 2],
        }

        #[expect(
            clippy::unused_self,
            reason = "the generated dispatch calls every handler as a method"
        )]
        impl $name {
            fn new() -> Self {
                $name {
                    motor_enabled: false,
                    fan_enabled: false,
                    supply_voltage: [lifecycle_api::Voltage::bounded(0); 2],
                }
            }

            fn lifecycle_gate(&self) -> &Gate {
                &GATE
            }

            $($handlers)*
        }

        $(#[$lint])*
        mod $module {
            wire_weaver::ww_codegen!(
                lifecycle_api :: $root for super::$name,
                server = true, no_alloc = true, use_async = false,
                property_model = "_=value_on_changed",
                hold_elements = 2,
                omit = [$($omit),*],
            );
        }
    };
}

version!(
    #[expect(
        clippy::unnested_or_patterns,
        reason = "the generated dispatch has a pattern for each level"
    )]
    More,
    more,
    BenchMore,
    [
        "fan.arming.state",
        "motor.arming.state",
        "supply.arming.state"
    ],
    {
        fn valid_indices_root_supply(&mut self) -> ValidIndices<'_> {
            ValidIndices::range_u32(0..2)
        }
        fn changed_supply_voltage(
            &mut self,
            _cx: &mut Context<'_, impl BlockingEventOut>,
            _index_chain: [ResourceIndex; 1],
        ) {
        }
        fn changed_motor_enabled(&mut self, _cx: &mut Context<'_, impl BlockingEventOut>) {}
        fn changed_fan_enabled(&mut self, _cx: &mut Context<'_, impl BlockingEventOut>) {}
    }
);

version!(Strict, strict, BenchStrict, ["supply.arming.state"], {
    fn valid_indices_root_supply(&mut self) -> ValidIndices<'_> {
        ValidIndices::range_u32(0..2)
    }
    fn changed_supply_voltage(
        &mut self,
        _cx: &mut Context<'_, impl BlockingEventOut>,
        _index_chain: [ResourceIndex; 1],
    ) {
    }
});

version!(Short, short, BenchShort, ["motor.arming.state"], {
    fn changed_motor_enabled(&mut self, _cx: &mut Context<'_, impl BlockingEventOut>) {}
});

pub fn more() -> &'static [Level] {
    More::new().levels()
}

pub fn strict() -> &'static [Level] {
    Strict::new().levels()
}

pub fn short() -> &'static [Level] {
    Short::new().levels()
}
