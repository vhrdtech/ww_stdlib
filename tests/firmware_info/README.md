# firmware_info

End-to-end tests of `ww_firmware_info`: a mock server on `ww_device::Server`, queried by the generated client through the real host event loop.

Its API root is [`firmware_info_api`](../firmware_info_api/README.md).

Run: `cargo nextest run -p firmware_info`
