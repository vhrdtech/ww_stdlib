# ww_report

Device info and bug report of any WireWeaver device, as a library. It covers firmware, board, ids, counters, log and
last reset, decoded with the device's ELF. `crash` symbolizes a crash record with its DWARF. It also has the rework
check flashing runs through a boot ROM (`rework_check`). `ww info` and `ww report` (`ww_std_cli`) print what it
collects.

Documentation: `docs/device_contract.md`, `docs/ww_board_info.md`, and the CLI reference of the WireWeaver book.
