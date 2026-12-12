# io_i2c

End-to-end tests of `ww_i2c`: a mock server on `ww_device::Server`, queried by the generated client through the real host event loop.

Its API root is [`io_i2c_api`](../io_i2c_api/README.md).

Run: `cargo nextest run -p io_i2c`
