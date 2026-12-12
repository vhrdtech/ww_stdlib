# ww_stdlib changelog

The standard API crates were developed inside the wire_weaver repository from 2024, under `ww_stdlib/` there. In
November 2026 they moved to their own repository, vhrdtech/ww_stdlib, with their history, helpers, host tools, tests,
examples, board examples and docs pages. Each crate keeps its own `CHANGELOG.md`; this file summarizes changes to
the repository.

## [Unreleased]

### Changed

- `ww_firmware_info::build::emit` takes the writer of the cargo directives; `ww_gpio_hl` no longer prints in `wait_for_edge`.
- `picoboot_host` comes by plain git, pinned by `Cargo.lock`, no longer by the `v0.1.3` tag.
- New shared helper `ww_rework_guard` (firmware and host) holds the rework guard's boot check; `ww_board_info` drops `ww_settings`.
- `ww_counters::host` moved to `ww_report::counters_source`: the API crate no longer depends on `cnt_core`.
- The crate map `layers.toml` gives every crate its layer; `spl check` holds dependency edges and no_std builds to it.
- `deny.toml` refuses duplicate crate versions; each third-party duplicate is listed with the crates that pull it.
- Locks take cnt 0.5.5 with ruzstd 0.9.1 (RUSTSEC-2026-0344) and a cap on decompressed release archives.
- Locks take serde_json 1.0.157 (RUSTSEC-2026-0649, -0650, -0659) and replace yanked serde 1.0.229, pin-project-lite 0.2.17.
- `deny.toml`: cargo-deny allows git sources only from the vhrdtech and romixlab orgs, permissive licences and MPL-2.0.
- Every crate inherits `rust-version = "1.100"`, the oldest Rust that builds the workspace (was 1.88, undeclared by most).
- Builds on typed common-error details (STD-139): helpers take any detail type, and host helpers keep `CommonReply`. New test pair `tests/gpio_detail` mounts `ww_gpio::Bank` with a detail type of its own; trait snapshots are unchanged.
- Requires wire_weaver 0.7.0 and its siblings; examples and the DFU scenarios follow SRV-66 (`process_bytes` takes an `EventQueue`, `type Lock`).
- New crate `ww_boot_rom`: updates through the RP2040/RP2350 and STM32 boot ROMs, moved from `wire_weaver_client::follow` (CLT-21); `ww_std_cli` uses it.
- Book: the crate pages include their code from compiled and tested sources; several examples that did not compile are fixed.
- Book: the Basic chapters' pages mark glossary terms, keep sentences short and name the next page (DOC-17).
- Book: reference pages for `ww_counters`, `ww_dfu` and `ww_recorder` with their traits, types and errors from the sources.
- Book: command reference pages for `ww dfu`, `counters`, `report`, `board` and `pins`, help text from `ww_std_cli`; see `docs/cli_*.md`.
- `ww_std_cli`'s tap test moved to vhrdtech/ww_tools with the tap decoder (TR-14).
- Docs name the Portwright repo `portwright` (was `typec_dongle`, renamed).
- Book: firmware update pages rewritten as chapters, with a flash layout figure and code from the scenario tests.
- Book: recorder chapter in two pages, with code from the trait and its test (STD-34).
- Book: counters chapter, with code and a terminal view from the tests (STD-25).
- Book: logic analyzer capture chapter; new test pair `tests/logic_analyzer` serving the analyzer in process (STD-21).
- Book: analog, block device and SD card chapters, and the bus slave page as a chapter, with code from the tests (STD-13).
- Book: 12 figures in the guide chapters (DFU flow, leases, triggers, the recorder log); shorter sentences across the pages.
- Locks (the workspace and every `examples_mcu/*`) take wire_weaver 3b59cb59 with mount slots, model format 0.7.0 (SRV-76). The 0.6.0 snapshots still read, so none is re-saved.

### Breaking

- ww_log: `LogText` has global id 2^30 instead of 14, short ids stay for frequent calls (API-20).
- `LastReset`, `UserInfo`, `Counters`, `ww_dfu::Inventory` have global ids 144-147, out of the 1-byte range (API-20).
- Repository: the API crates, `ww_bus_slave`, `ww_defmt_logger`, `ww_gpio_hl`, `ww_i2c_hl`, `ww_report`, `ww_pin_probe` and `ww_std_cli` live in vhrdtech/ww_stdlib; take them by git from there, not from wire_weaver.
- Layout: the crates sit at the repository root (`ww_gpio/`, not `ww_stdlib/ww_gpio/`) and their docs pages in `docs/` (assembled into the book's Standard library section).
- The board examples (`examples_mcu/mcu_qemu`, `nucleo_h743zi2`, `usb_stm32h725ig`, `rp2`) hold only the firmware that uses these APIs: `qemu-bus-slave`, `nucleo-h743zi2-all-gpio`, `stm32h725ig-all-gpio`, `stm32h725ig-uart` and `rp2_usb_log`; the framework benches of those boards stay in wire_weaver.

### Features

- Sensor node example that tells about itself, simulated: `node_sim`, `node_about`, `node.py`, a `ww info` transcript (EX-24).
- UART bridge example simulated on the PC: a GPS receiver and a loopback, `uart_sim`, `uart_bridge`, `uart.py` (EX-23).
- GPIO expander example simulated on the PC: `all_gpio_sim`, `all_gpio_blink`, `gpio.py`, golden book outputs (EX-22).
- The API traits declare what each item does with `#[effect(..)]`; snapshots and fixture pins saved again (API-58).
- The `nucleo_g0b1re_api` fixture's tests list wire_weaver's `Meta::track` (API-71) as not compared; its pins stay.
- Snapshots of ww_i2c, ww_spi, ww_uart, ww_can_bus, ww_pin_diag, ww_dfu and ww_gpio saved again in model format 0.6.0 (API-71).
- Dependencies by git: `shrink_wrap` from romixlab/shrink_wrap, `exact_units` from romixlab/exact_units, the base crates from vhrdtech/ww_base and the framework from vhrdtech/wire_weaver; `Cargo.lock` pins each commit.
- `tests/stdlib_evolution` and `tests/global_ids` check the crates of this repository; the snapshots they refer to come from the checkouts `Cargo.lock` pins (TOOL-31, API-20).
- `tests/nucleo_g0b1re_fixture`: the frozen `nucleo_g0b1re_api` evolution fixture and its tests, from wire_weaver; `just refresh-fixture-pins` refreshes its pins (EVO-70).
- `just api-check` and `just save-snapshots` run `ww api check` and `ww api save` over every crate with `api_snapshots/`, through `ww_std_cli`'s never-installed `ww` example.

### Fixes

- `ww_std_cli`: follows `wire_weaver_cli` dropping the global `--monitor` / `--capture` flags and `GlobalFlags::DeviceAndTap`.

