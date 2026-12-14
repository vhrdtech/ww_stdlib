//! Test API root for `ww_uart`: every trait of the crate at one level, used by `tests/io_uart`.
#![cfg_attr(not(feature = "std"), no_std)]

use ww_api::prelude::*;

#[ww_api_root]
pub trait IoUartTest {
    ww_impl!(uart: ww_uart::Uart);
}

/// Test API root for `ww_uart`'s local trait, used by `tests/io_uart`: two ports, served through the generated
/// `IoUartLocalTestLocal` that reaches each element's `ww_uart::UartLocal`.
#[ww_api_root]
pub trait IoUartLocalTest {
    ww_impl!(uart[]: ww_uart::Uart);
}

#[cfg(feature = "local")]
mod local {
    wire_weaver::ww_codegen!(crate::IoUartLocalTest, local_trait = "IoUartLocalTestLocal");
}
#[cfg(feature = "local")]
pub use local::{IoUartLocalTestLocal, IoUartLocalTestLocalByPath};
