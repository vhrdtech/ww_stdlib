//! Test API root for `ww_panel`, used by `tests/panel`.
#![cfg_attr(not(feature = "std"), no_std)]

use ww_api::prelude::*;

#[ww_api_root]
pub trait PanelTest {
    ww_impl!(panels: ww_panel::Panels);
}
