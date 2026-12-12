use wire_weaver::prelude::*;
use wire_weaver_client::Commander;

/// Generated client of `ww_i2c::I2c`, on the commander of one attachment.
pub(crate) struct I2cClient {
    pub(crate) cmd: Commander,
}

#[cfg_attr(
    not(test),
    expect(
        clippy::wildcard_imports,
        reason = "the generated client names what it needs from the parent module; test builds allow `super::*`"
    )
)]
mod i2c_client {
    use super::*;
    ww_impl!(
        ww_i2c :: I2c for I2cClient,
        client = "trait_client",
        no_alloc = false,
        use_async = true,
    );
}
