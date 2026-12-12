//! Test API root for `ww_pixels`, used by `tests/pixels`.
#![cfg_attr(not(feature = "std"), no_std)]

use ww_api::prelude::*;

#[ww_api_root]
pub trait PixelsTest {
    ww_impl!(strip: ww_pixels::PixelStrip);
}
