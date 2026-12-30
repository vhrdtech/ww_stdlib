//! Test API roots for `ww_lifecycle`, used by `tests/lifecycle`: a bench, and the same bench in later versions of its
//! API.
#![cfg_attr(not(feature = "std"), no_std)]

use ww_api::prelude::*;
use ww_si::prefix::Milli;
use ww_si::units::Volt;
use ww_si::{Fixed, Range};

/// An output voltage the supply can set.
pub type Voltage = Fixed<Volt, Milli, u16, Range<0, 5000>>;

// --8<-- [start:bench]
/// A test bench.
#[ww_api_root]
pub trait Bench {
    ww_impl!(lifecycle: ww_lifecycle::LifecycleInfo);
    #[lifecycle(hold = optional, time = "2 s", time_max = "5 s", keep_going = allowed)]
    ww_impl!(supply[]: Supply);
    #[lifecycle(hold = required, time = "500 ms", time_max = "1 s")]
    ww_impl!(motor: Motor);
}
// --8<-- [end:bench]

/// A later bench: one level more, and the others in another order.
#[ww_api_root]
pub trait BenchMore {
    #[lifecycle(hold = optional, time = "1 s", time_max = "3 s", keep_going = allowed)]
    ww_impl!(fan: Motor);
    #[lifecycle(hold = required, time = "500 ms", time_max = "1 s")]
    ww_impl!(motor: Motor);
    #[lifecycle(hold = optional, time = "2 s", time_max = "5 s", keep_going = allowed)]
    ww_impl!(supply[]: Supply);
}

/// A later bench: the motor is gone, and the supply is stricter.
#[ww_api_root]
pub trait BenchStrict {
    #[lifecycle(hold = required, time = "500 ms", time_max = "1 s")]
    ww_impl!(supply[]: Supply);
}

/// A later bench: the motor's hold time is limited to less, and it may keep going.
#[ww_api_root]
pub trait BenchShort {
    #[lifecycle(hold = required, time = "100 ms", time_max = "200 ms", keep_going = allowed)]
    ww_impl!(motor: Motor);
}

// --8<-- [start:armed]
/// The [Bench] of a device whose levels programs arm through a trait: the same names, times and safe values.
#[ww_api_root]
pub trait ArmedBench {
    ww_impl!(lifecycle: ww_lifecycle::LifecycleInfo);
    #[lifecycle(hold = optional, time = "2 s", time_max = "5 s", keep_going = allowed)]
    ww_impl!(supply[]: ArmedSupply);
    #[lifecycle(hold = required, time = "500 ms", time_max = "1 s")]
    ww_impl!(motor: ArmedMotor);
}

/// One output of a supply.
#[ww_trait]
#[effect(actuate)]
pub trait ArmedSupply {
    /// Output voltage
    #[safe(Voltage::bounded(0))]
    property!(rw voltage: Voltage);
    /// Who watches it.
    ww_impl!(arming: ww_arming::Arming);
}
// --8<-- [end:armed]

/// Something that turns.
#[ww_trait]
#[effect(actuate)]
pub trait ArmedMotor {
    /// It turns.
    #[safe(false)]
    property!(rw enabled: bool);
    /// Who watches it.
    ww_impl!(arming: ww_arming::Arming);
}

/// One output of a supply.
#[ww_trait]
#[effect(actuate)]
pub trait Supply {
    /// Output voltage
    #[safe(Voltage::bounded(0))]
    property!(rw voltage: Voltage);
}

/// Something that turns.
#[ww_trait]
#[effect(actuate)]
pub trait Motor {
    /// It turns.
    #[safe(false)]
    property!(rw enabled: bool);
}

/// One level that can be held, weighed by `examples_mcu/mcu_qemu`.
#[ww_api_root]
pub trait Bare {
    #[lifecycle(hold = required, time = "500 ms", time_max = "1 s", keep_going = allowed)]
    ww_impl!(motor: Motor);
}

/// [Bare] with its lifecycle shown.
#[ww_api_root]
pub trait BareShown {
    #[lifecycle(hold = required, time = "500 ms", time_max = "1 s", keep_going = allowed)]
    ww_impl!(motor: Motor);
    ww_impl!(lifecycle: ww_lifecycle::LifecycleInfo);
}

/// [Bare] in a device that also has an observed property.
#[ww_api_root]
pub trait Observed {
    #[lifecycle(hold = required, time = "500 ms", time_max = "1 s", keep_going = allowed)]
    ww_impl!(motor: Motor);
    /// Output voltage
    property!(ro+observe output: Voltage);
}

/// [Observed] with its lifecycle shown.
#[ww_api_root]
pub trait ObservedShown {
    #[lifecycle(hold = required, time = "500 ms", time_max = "1 s", keep_going = allowed)]
    ww_impl!(motor: Motor);
    /// Output voltage
    property!(ro+observe output: Voltage);
    ww_impl!(lifecycle: ww_lifecycle::LifecycleInfo);
}
