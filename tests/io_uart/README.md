# io_uart

End-to-end tests of `ww_uart`: a mock server on `ww_device::Server`, queried by the generated client through the real host event loop.

Its API root is [`io_uart_api`](../io_uart_api/README.md).

Run: `cargo nextest run -p io_uart`
