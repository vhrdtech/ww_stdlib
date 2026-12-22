# Changelog

## Unreleased

### Features

- `is_rp_bootsel` and `is_stm32_dfu` match with `ww_usb_id::UsbMatch`, as the removed `follow::usb_id` is gone (STD-139).
- `ab::plan` and `ab::apply`: on an RP2350 with a partition table the image goes into the partition that did not boot and is booted with `FLASH_UPDATE`; a firmware's own table (`Layout::from_elf`) must match the board's or replaces it only when asked (STD-143).
- `rp2_update_planned_with` takes the image's `Layout`; `rp2_update_with` places the image as the boot ROM places a UF2.
- `ab::bootsel_reason` says why a board is in BOOTSEL from its boot ROM's record of the last boot.
- `UpdateError::Plan` when the image has no place on the board as it is.

## [0.8.0] - 2026-12-13

### Fixes

- `rp2_update` flashes embassy RP2350 ELFs: picoboot_host 0.1.3 skips `.bss` segments that carry file bytes.

### Features

- New crate: `rp2_update`, `stm32_dfu_update` and their `_with` forms, `Timeouts`, `open_retrying`, `rp2350_serial`, `stm32_serial`, moved from `wire_weaver_client::follow` (CLT-21).
- `Kind::of` tells a WireWeaver device, an RP boot ROM in BOOTSEL and an STM32 bootloader apart; it replaces `wire_weaver_client::follow::Found`.
- `stm32g0`: first flash of an STM32G0B1 and its `nBOOT_SEL` option bit; feature `sim` simulates the board (STD-147).
