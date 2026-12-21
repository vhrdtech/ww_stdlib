//! Test API root of a CAN adapter for `tests/can_bridge`: its channels as an array of `ww_can_bus::Can`, as a simple
//! bridge declares them.
#![cfg_attr(not(feature = "std"), no_std)]

use ww_api::prelude::*;

#[ww_api_root]
pub trait CanAdapter {
    ww_impl!(can[]: ww_can_bus::Can);
}
