//! Test API root for `ww_can_bus`, used by `tests/io_can`.
#![cfg_attr(not(feature = "std"), no_std)]

use ww_api::prelude::*;

#[ww_api_root]
pub trait IoCanTest {
    ww_impl!(can: ww_can_bus::Can);
}

// --8<-- [start:gateway]
/// A gateway that leaves the bus when the program behind it is gone.
#[ww_api_root]
pub trait Gateway {
    #[lifecycle(hold = optional, time = "500 ms", time_max = "2 s", steps = "leaves the bus", limit = "100 ms")]
    ww_impl!(can: ww_can_bus::Can);
}
// --8<-- [end:gateway]
