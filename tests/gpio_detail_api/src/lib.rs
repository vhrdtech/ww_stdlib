//! A device that mounts `ww_gpio::Bank` and names its own common-error detail type (API-80): `Bank` keeps its
//! signatures, the device refuses a pin claim with a `PinDetail` instead of English text. Used by
//! `tests/gpio_detail`.
#![cfg_attr(not(feature = "std"), no_std)]

use ww_api::prelude::*;

// --8<-- [start:root]
#[ww_api_root(detail = PinDetail)]
pub trait GpioDetailTest {
    ww_impl!(bank[]: ww_gpio::Bank);
}

/// Who holds a pin, or why the device refuses a claim: the detail of the common errors `InUse` and `Refused`. Its
/// doc lines are the text a host prints.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    display,
    derive(Debug, PartialEq, Eq, Clone, Copy),
    ww_repr = unib32
)]
pub enum PinDetail {
    /// the LEDs
    Leds,
    /// the console UART
    Console,
    /// a safety rule: the pin is a supply enable
    SupplyEnable,
}
// --8<-- [end:root]
