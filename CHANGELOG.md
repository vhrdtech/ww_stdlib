# ww_stdlib changelog

The standard API crates were developed inside the wire_weaver repository from 2024, under `ww_stdlib/` there. In
November 2026 they moved to their own repository, vhrdtech/ww_stdlib, with their history, helpers, host tools, tests,
examples, board examples and docs pages. Each crate keeps its own `CHANGELOG.md`; this file summarizes changes to
the repository.

## [Unreleased]

## [0.36.0] - 2026-12-31

### Changed

- **Breaking:** the crates need wire_weaver 0.33.0.

### Fixed

- Two tasks waiting on one device client no longer run out of places.

## [0.35.0] - 2026-12-31

### Changed

- **Breaking:** the crates need wire_weaver 0.32.0 and exact_units 0.3.4; snapshots saved again.

### Added

- `ww_panel`: panels of modules and devices as evolvable types, read in place from flash (STD-153).
- `ww_panel_kdl`: panels as KDL 2.0 text, errors with their line, for programs and build scripts (STD-154).
- `ww_kdl`: strict KDL 2.0 documents with units and limits, for other document formats (STD-155).

## [0.34.0] - 2026-12-31

### Changed

- **Breaking:** the crates need wire_weaver 0.31.0, which has no hold requests and no `ww hold` (SRV-118).

## [0.33.0] - 2026-12-31

### Changed

- **Breaking:** `ww_lifecycle_device` and `ww_usb_net` serve armed levels only; holds are gone (STD-149, STD-148).

### Fixed

- `ww_can_bridge`: a bus whose board goes says why (STD-146).

## [0.32.0] - 2026-12-31

### Changed

- `ww_can_bus`: state properties are `+observe`; breaking for Rust servers and clients (STD-152).
- The crates need wire_weaver 0.30.0.

### Fixed

- `ww dfu` and rework commands leave the hub alone with `WW_HUB=off`.

## [0.31.0] - 2026-12-31

### Added

- `ww_lifecycle`, `ww_lifecycle_device`: armed levels beside holds, and a call for each part of a choice (STD-149).
- `ww_usb_net`: a network client can arm levels, with the feature `arming` (STD-148).
- `ww_can_bus`: a program can arm a controller, where the API declares a hold time (STD-151).

### Changed

- **Breaking:** a server of a held `ww_can_bus::Can` with `Holds` adds `omit = ["can.arming"]` (STD-151).
- **Breaking:** a server with `lifecycle.choices` implements three more calls of `ww_lifecycle` (STD-149).
- **Breaking:** takes wire_weaver 0.29.0: a server with a mount slot turns on `ww_device/mounts` (SRV-129).

## [0.30.0] - 2026-12-29

### Changed

- **Breaking:** takes wire_weaver 0.28.0: CAN slots on real boards; drivers with `can::hold::Hold` need edits.

## [0.29.1] - 2026-12-28

### Changed

- Takes wire_weaver 0.27.3: time-triggered CAN and a new model format; each device's API hash changes once.

## [0.29.0] - 2026-12-27

### Changed

- **Breaking:** takes wire_weaver 0.27.0 and exact_units 0.3.1: redundant CAN, constant answers, the `Arming` trait.

## [0.28.0] - 2026-12-27

### Changed

- **Breaking:** takes wire_weaver 0.26.0 and shrink_wrap b46d206: less flash for served lists and batched properties.

## [0.27.0] - 2026-12-27

### Added

- `ww_lifecycle_device`: `ShownHolds` and `HeldLevels` take a `SmallHolds` table without the detailed report (STD-149).

### Changed

- **Breaking:** takes wire_weaver 0.25.0: smaller holds, and `holds = false` for firmware that takes none.

## [0.26.1] - 2026-12-27

### Added

- `ww_usb_net`: a network client can hold levels, with the feature `lifecycle` and `ApiServer::with_lifecycle` (STD-148).

## [0.26.0] - 2026-12-27

### Added

- `ww_lifecycle`, `ww_lifecycle_device`: last action, open holds and stored choices of a device's held levels (STD-149).

### Changed

- **Breaking:** takes wire_weaver 0.24.0: a hand-written `lifecycle::Level` needs a `key`; generated servers have it.

## [0.25.0] - 2026-12-26

### Changed

- **Breaking:** takes wire_weaver 0.23.0: `ww` has `lifecycle` and `hold`, firmware can declare holds and safe values.

## [0.24.0] - 2026-12-25

### Changed

- **Breaking:** takes wire_weaver 0.22.0: its CAN driver keeps received frames in a queue that the firmware declares.

## [0.23.0] - 2026-12-24

### Changed

- **Breaking:** takes wire_weaver 0.21.0: `ApiInfo` has a `board` field, the time master is the time leader.

## [0.22.0] - 2026-12-24

### Added

- `ww_usb_net`: `WW_DEV_APP_SITE` lets a dev build load the web app from another site; a release build refuses it.

### Changed

- **Breaking:** takes wire_weaver 0.20.0, link w2 only: update firmware and hosts together (EVO-113).
- Boards with a link w1 firmware need `ww` 0.12.0 or older.

## [0.21.0] - 2026-12-23

### Changed

- **Breaking:** takes wire_weaver 0.19.0: rebuild what links these crates.

## [0.20.0] - 2026-12-23

### Changed

- **Breaking:** takes exact_units 0.2.0, with ww_base and wire_weaver on it.

## [0.19.0] - 2026-12-23

### Changed

- **Breaking:** Take wire_weaver 0.18.0: rebuild what links these crates. `ww` gains `bus`.

## [0.18.1] - 2026-12-23

### Added

- `ww_usb_net`: the device side of a USB network interface, shared by firmwares (STD-148).

### Fixed

- Error lists of `ww_i2c`, `ww_gpio` and `ww_uart` name `NoPower`, `InUse` and `Refused` where devices answer them; same wire.

## [0.18.0] - 2026-12-22

### Changed

- **Breaking:** wire_weaver 0.17.0: a crate that also names it takes the same version.
- **Breaking:** `ww_can_bridge` tells the bus its bit rates, on the `CanInterface` after wire_weaver 0.16.0 (CBUS-16).
- `ww list --can` lists the `ww_can_bus` devices, and `ww_can:LABEL@RATE` opens one by its label. See `ww_can_bridge`.

## [0.17.0] - 2026-12-22

### Changed

- **Breaking:** takes wire_weaver 0.16.0: its API crates and firmware need the same.


### Fixed

- `ww_can@RATE` picks the one USB device serving `ww_can_bus`. See `ww_can_bridge`.

## [0.16.0] - 2026-12-21

### Added

- `ww_can_bridge`: a `ww_can_bus` device as the host's CAN interface, `ww_can` in `ww` (STD-146).

### Changed

- **Breaking:** takes wire_weaver 0.15.0: its API crates and firmware need the same.

## [0.15.0] - 2026-12-21

### Changed

- **Breaking:** needs wire_weaver's TR-28: backends pass `process_bytes`' origin on, `serve` helpers take any session count.
- **Breaking:** takes wire_weaver 0.13.0 (and ww_base with the Chorus discovery ids): its API crates and firmware need the same, see wire_weaver's 0.13.0 notes (TR-27 priority on `write_message`, API-66 `EventKind::Queued`, STD-139 `usb_id`).

## [0.14.0] - 2026-12-21

### Changed

- The crates take wire_weaver 0.12.0.
- 22 API crates take a patch version for exact_units 0.1.2.

## [0.13.0] - 2026-12-20

### Added

- `ww_can_bus::SNAPSHOT_BUNDLE` embeds the crate's API bundle, so a recording of frames describes their type (STD-145).

## [0.12.0] - 2026-12-20

### Added

- `ww_can_bus::FULL_VERSION` and `WIRE` name the crate's version and wire version (STD-144).

### Changed

- Moves to ww_usb_id (STD-139): `ww_boot_rom` and the examples use `UsbMatch`, `UsbId` and `UsbDevice`.
- **Breaking:** requires wire_weaver 0.11; locks move to its landed `next` 395a5525 and shrink_wrap 109d1c2.
  wire_weaver_client promises now run on im_promise (CLT-101); `ww_gpio_hl` follows.

## [0.11.0] - 2026-12-18

### Changed

- **Breaking:** requires wire_weaver 0.10; locks move to its landed `next` and ww_base `a009f32`.

## [0.10.0] - 2026-12-15

### Added

- `ww dfu rp flash` and `ww_boot_rom` write RP2350 boards with A/B partitions: into the partition that did not boot, with the firmware's own table only when asked (`--write-table`), and confirm a trial image with `--follow` (STD-143).

### Changed

- **Breaking:** requires wire_weaver 0.9; protocol stays `w3.0`; `Unpack::unpack` returns `StreamError` (CLT-89).


### Fixed

- `ww_rework_guard` has its 0.9.0 snapshot.

## [0.9.0] - 2026-12-14

### Added

- `ww_i2c` and `ww_uart` traits as local Rust traits behind feature `local`, so parents' local traits reach them (CLT-58).

## [0.8.0] - 2026-12-13

### Changed

- **Breaking:** byte limits of the API crates and helpers are typed (`Bytes`, `Count`) instead of `usize`; same wire.
- **Breaking:** `ww_sd`'s `CardStatus` has typed flags and the card's state instead of a `u32`; wire `w3.0`.
- **Breaking:** `ww_recorder`'s card speed classes are enums in an `Option` instead of `u8`; wire `w4.0`.
- **Breaking:** `ww_pin_probe` gives a connector's `span` named edges in `Millimeters`.


### Fixed

- `ww_bus_slave` stops an I2C read's fill count at 65535 instead of overflowing.
- `ww_rework_guard` has its 0.7.0 snapshot.

## [0.7.0] - 2026-12-13

### Changed

- **Breaking:** requires wire_weaver 0.8.0: protocol `w3.0`; hosts and devices of the older line refuse each other (SRV-98, API-80).

## [0.6.0] - 2026-12-13

### Changed

- ww_pin_probe: `mock::MockBoard` builds only with the `fakes` feature.
- Typed fields no longer repeat their unit: `ww_i2c`, `ww_adc`, `ww_pwm`, `ww_recorder` and `ww_uart` renames; same wire.
- `ww_report` holds the build record size as `Bytes`; `ww info --format json` is unchanged.
- `ww_defmt_logger::DefmtLogger::pending` returns `Bytes<u32>` (was `pending_bytes() -> usize`).
- `ww_signal_generator` types its resolution, square duty and pattern memory with units; the wire is unchanged.
- `ww_board_info::image::Locator` holds its store, page and word sizes as `Bytes`.
- `ww_firmware_info::build::format_utc` and `ww_report`'s `LastReset::uptime` take typed times; JSON unchanged.
- `ww_bus_slave` hooks take the device clock as `DeviceMicros` (wrapping `u32` µs) instead of a bare `u32`.
- New API crate `ww_pixels`: an addressable pixel strip's effect, colour, period, brightness and host-drawn frames (STD-142).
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
- Helpers take any common-error detail type; host helpers keep `CommonReply`; new test pair `tests/gpio_detail` (STD-139).
- Requires wire_weaver 0.7.0: `process_bytes` takes an `EventQueue`, servers declare `type Lock` (SRV-66).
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
- Book: analog, block device, SD card and bus slave chapters, with code from the tests (STD-13).
- Book: 12 figures in the guide chapters (DFU flow, leases, triggers, the recorder log); shorter sentences across the pages.
- Locks take wire_weaver 3b59cb59 with mount slots, model format 0.7.0; 0.6.0 snapshots still read (SRV-76).

### Breaking

- ww_log: `LogText` has global id 2^30 instead of 14, short ids stay for frequent calls (API-20).
- `LastReset`, `UserInfo`, `Counters`, `ww_dfu::Inventory` have global ids 144-147, out of the 1-byte range (API-20).
- Repository: the API crates and their helpers live in vhrdtech/ww_stdlib; take them by git from there.
- Layout: crates sit at the repository root, their pages in `docs/`, assembled into the book.
- Board examples hold only firmware using these APIs; the boards' framework benches stay in wire_weaver.

### Features

- Sensor node example that tells about itself, simulated: `node_sim`, `node_about`, `node.py`, a `ww info` transcript (EX-24).
- UART bridge example simulated on the PC: a GPS receiver and a loopback, `uart_sim`, `uart_bridge`, `uart.py` (EX-23).
- GPIO expander example simulated on the PC: `all_gpio_sim`, `all_gpio_blink`, `gpio.py`, golden book outputs (EX-22).
- The API traits declare what each item does with `#[effect(..)]`; snapshots and fixture pins saved again (API-58).
- The `nucleo_g0b1re_api` fixture's tests list wire_weaver's `Meta::track` (API-71) as not compared; its pins stay.
- Snapshots of ww_i2c, ww_spi, ww_uart, ww_can_bus, ww_pin_diag, ww_dfu and ww_gpio saved again in model format 0.6.0 (API-71).
- Dependencies come by git from their own repositories; `Cargo.lock` pins each commit.
- `tests/stdlib_evolution` and `tests/global_ids` check this repository's crates against the pinned snapshots (TOOL-31, API-20).
- `tests/nucleo_g0b1re_fixture`: the frozen `nucleo_g0b1re_api` evolution fixture and its tests, from wire_weaver; `just refresh-fixture-pins` refreshes its pins (EVO-70).
- `just api-check` and `just save-snapshots` check and save every crate's `api_snapshots/` through the `ww` example.

### Fixes

- `ww_std_cli`: follows `wire_weaver_cli` dropping the global `--monitor` / `--capture` flags and `GlobalFlags::DeviceAndTap`.
