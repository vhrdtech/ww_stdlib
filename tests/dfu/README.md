# dfu

A fake A/B device with its inactive slot in RAM, driven by the host client through every `ww_dfu` trait. Checks that the traits go through codegen and work end to end.

Its API root is [`dfu_api`](../dfu_api/README.md).

Run: `cargo nextest run -p dfu`
