//! Test API root for `ww_logic_analyzer`: the capture trait at the root, used by `tests/logic_analyzer`.
#![cfg_attr(not(feature = "std"), no_std)]

use ww_api::prelude::*;

// --8<-- [start:api]
#[ww_api_root]
pub trait LogicAnalyzerTest {
    ww_impl!(la: ww_logic_analyzer::LogicAnalyzer);
}
// --8<-- [end:api]
