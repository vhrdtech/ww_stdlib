# Changelog

## Unreleased

### Features

- `ww list --can` and the completion of `--can` name the `ww_can_bus` devices, through `ww_can_bridge::list` (STD-146).
- Opens `ww_can` CAN buses: a `ww_can_bus` device as the host's CAN interface, through `ww_can_bridge` (STD-146).
- `ww dfu rp flash` writes RP2350 boards with A/B partitions into the partition that did not boot; `--write-table` writes an ELF's own partition table when the board's differs, which otherwise stops the flash; `--follow` confirms a trial image (STD-143).
- `ww dfu rp info` says why an RP2350 is in BOOTSEL: asked, repeated crashes or a key held at plug-in (STD-143).

### Fixes

- `ww dfu rp flash --follow` says the board is back in BOOTSEL and why, from the board's record of its last boot, instead of always blaming an unknown rework (P2401#15dec-1633).
- `ww dfu rp flash --follow` retries the trial confirm for 3 s while udev grants access to the firmware.

## [0.8.0] - 2026-12-13

### Fixes

- `ww dfu rp flash` and `ww dfu reboot` take an in-place node without staging to its boot ROM.
- `ww dfu rp` retries opening PICOBOOT for 3 s, as udev can grant access after the boot ROM shows up.

### Changed

- `ww pins tui --interval-ms` help names the 10 ms floor the command applies.
- `ww dfu rp` and `ww dfu stm32` flash through `ww_boot_rom`; `-s` completes boot ROM serials through `SerialSource` (CLT-21).
- The tap test of global trait naming moved to vhrdtech/ww_tools with the tap decoder (TR-14); `ww monitor`, `stats`, `capture` are gone.

### Features

- The help of every command of this crate is a golden file in `docs/generated/cli/`; `ww pins tui` help names the book page (DOC-17).
- `ww dfu flash` runs `ww chunky flash` in process when the binary links `chunky_ww_cli`, else the `ww-chunky` plugin (TOOL-39).
- `ww board rework` and the `ww dfu` commands print a common error the device answered with by its text (STD-16).
- New crate (TOOL-36): `ww board`, `counters`, `dfu`, `pins`, `report` and the device parts of `info` and `sync`, moved from `wire_weaver_cli`, register themselves.

### Fixes

- `ww dfu stm32 flash --follow` no longer reports a refused boot when the ROM is still on the bus after the jump (TOOL-29).
- `ww info` prints its API and hello lines once; they were printed twice.
- `ww board`, `counters`, `dfu`, `pins` and `report` follow `wire_weaver_cli` dropping `GlobalFlags::DeviceAndTap` with the link tap: they declare `GlobalFlags::Device`.
