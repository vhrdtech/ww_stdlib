# Changelog

## Unreleased

### 🚀 Features

- New crate: `rp2_update`, `stm32_dfu_update` and their `_with` forms, `Timeouts`, `open_retrying`, `rp2350_serial`, `stm32_serial`, moved from `wire_weaver_client::follow` (CLT-21).
- `Kind::of` tells a WireWeaver device, an RP boot ROM in BOOTSEL and an STM32 bootloader apart; it replaces `wire_weaver_client::follow::Found`.
