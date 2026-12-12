# ww_stdlib

[![CI](https://github.com/vhrdtech/ww_stdlib/actions/workflows/ci.yml/badge.svg)](https://github.com/vhrdtech/ww_stdlib/actions/workflows/ci.yml)

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/vhrdtech/wire_weaver/master/docs/assets/wire_weaver_logo-dark.png">
  <img src="https://raw.githubusercontent.com/vhrdtech/wire_weaver/master/docs/assets/wire_weaver_logo.png" alt="WireWeaver logo" width="480"/>
</picture>
</p>

> The [WireWeaver](https://github.com/vhrdtech/wire_weaver) standard library: ready-made API traits and types for
> devices and the hosts that talk to them.

Instead of designing its own GPIO, logging or firmware update API, a device picks the crates it needs and puts their
traits into its API; a host (driver, CLI, GUI) gets a matching typed client from the same codegen, and generic tools
(`ww`, Python, the dynamic client) understand the device because they know the same traits.

## Crates

### Device contract

Every device implements these, so one host tool asks the same questions of any of them.

| Crate | What |
| --- | --- |
| `ww_firmware_info` | firmware name, version, build, why it last reset |
| `ww_board_info` | board name, revision, variant, BOM, serial, reworks |
| `ww_uid` | the unit's unique ids (chip id, MAC, ...) |
| `ww_user_info` | the label and notes a user gave the unit |
| `ww_counters` | the device's `cnt` counters, decoded on the host with the firmware's ELF |
| `ww_log` | the device's log: defmt frames or text records, as reliable streams |

### Device lifecycle

| Crate | What |
| --- | --- |
| `ww_dfu` | firmware update: A/B and one-slot schemes, inventory, staging, boot control |
| `ww_indication` | the device's indication LED |
| `ww_recorder` | control a recorder writing many tracks to an SD card or flash |

### IO

| Crate | What |
| --- | --- |
| `ww_gpio` | logical-pin GPIO: read, drive, reconfigure, watch edges |
| `ww_uart` | bridge a serial port, watch a link |
| `ww_can_bus` | CAN and CAN FD controllers, groups, TTCAN, CAN XL |
| `ww_i2c`, `ww_spi` | master transfers, bus sniffing, slave data paths |
| `ww_onewire` | 1-Wire transactions with strong pull-up |
| `ww_adc`, `ww_pwm` | analog inputs and streams; PWM outputs and capture |
| `ww_logic_analyzer`, `ww_signal_generator` | triggered captures; pattern and waveform generation |
| `ww_memory` | 8- and 32-bit memory and register access, with watches |
| `ww_pin_diag` | a board's digital points for bring-up and production tests |
| `ww_block`, `ww_sd` | block devices (SD card, eMMC, flash); raw SD card access |
| `ww_interned` | strings sent as an index into the firmware's string table |

### Helpers and tools

| Crate | What |
| --- | --- |
| `ww_bus_slave` | device side of the I2C and SPI slave data paths |
| `ww_defmt_logger` | a defmt global logger feeding `ww_log` |
| `ww_gpio_hl`, `ww_i2c_hl` | typed host drivers over the GPIO and I2C traits (embedded-hal for I2C) |
| `ww_report`, `ww_pin_probe` | the device report and pin probing libraries |
| `ww_boot_rom` | firmware updates through a chip's boot ROM (RP2040/RP2350 BOOTSEL, STM32 system bootloader), following the device there and back |
| `ww_std_cli` | the `ww` commands of these APIs: board, counters, dfu, pins, report, ... |

The base types these APIs use (`ww_si` with `exact_units`, `ww_numeric`, `ww_version`, `ww_date_time`, `ww_error`)
and the id ledger (`ww_global`) live in [ww_base](https://github.com/vhrdtech/ww_base); the framework (codegen, the
runtime, the client, `ww_timebase`, `ww_client_server`) in [wire_weaver](https://github.com/vhrdtech/wire_weaver).

## All crates

<!-- spirit-level:crates -->
| Crate | Description |
|---|---|
| [`all_gpio`](examples/all_gpio) | Client of the GPIO expander example device, and the device simulated on a PC over WebSocket |
| [`all_gpio_api`](examples/all_gpio_api) |  |
| [`all_gpio_device`](examples/all_gpio_device) | The GPIO expander example device: one server for the device simulated on a PC and the firmware of a board |
| [`block_sd`](tests/block_sd) |  |
| [`block_sd_api`](tests/block_sd_api) |  |
| [`board_info`](tests/board_info) |  |
| [`board_info_api`](tests/board_info_api) |  |
| [`book`](tests/book) | Servers of the APIs in book_api: the ww_codegen! calls the crate pages in docs/ show |
| [`book_api`](tests/book_api) | The device APIs the crate pages in docs/ show: each page includes its marked section |
| [`counters`](tests/counters) |  |
| [`counters_api`](tests/counters_api) |  |
| [`defmt_log`](examples/defmt_log) |  |
| [`defmt_log_api`](examples/defmt_log_api) |  |
| [`device_report`](tests/device_report) |  |
| [`device_report_api`](tests/device_report_api) |  |
| [`dfu`](tests/dfu) |  |
| [`dfu_api`](tests/dfu_api) |  |
| [`dfu_app_api`](tests/dfu_app_api) |  |
| [`dfu_lean_app_api`](tests/dfu_lean_app_api) |  |
| [`dfu_scenarios`](tests/dfu_scenarios) |  |
| [`dfu_updater_api`](tests/dfu_updater_api) |  |
| [`firmware_info`](tests/firmware_info) |  |
| [`firmware_info_api`](tests/firmware_info_api) |  |
| [`global_ids`](tests/global_ids) | Checks that every public trait of this repository's crates has an id in the ww_global registry (API-20). |
| [`gpio_detail`](tests/gpio_detail) | Tests a device that mounts ww_gpio::Bank and refuses a pin claim with a typed common-error detail |
| [`gpio_detail_api`](tests/gpio_detail_api) | A device mounting ww_gpio::Bank with its own common-error detail type (API-80) |
| [`indication`](tests/indication) |  |
| [`indication_api`](tests/indication_api) |  |
| [`io_adc`](tests/io_adc) |  |
| [`io_adc_api`](tests/io_adc_api) |  |
| [`io_can`](tests/io_can) |  |
| [`io_can_api`](tests/io_can_api) |  |
| [`io_can_group`](tests/io_can_group) |  |
| [`io_can_group_api`](tests/io_can_group_api) |  |
| [`io_gpio`](tests/io_gpio) |  |
| [`io_gpio_api`](tests/io_gpio_api) |  |
| [`io_i2c`](tests/io_i2c) |  |
| [`io_i2c_api`](tests/io_i2c_api) |  |
| [`io_onewire`](tests/io_onewire) |  |
| [`io_onewire_api`](tests/io_onewire_api) |  |
| [`io_pwm`](tests/io_pwm) |  |
| [`io_pwm_api`](tests/io_pwm_api) |  |
| [`io_spi`](tests/io_spi) |  |
| [`io_spi_api`](tests/io_spi_api) |  |
| [`io_uart`](tests/io_uart) |  |
| [`io_uart_api`](tests/io_uart_api) |  |
| [`log_defmt`](tests/log_defmt) |  |
| [`log_defmt_api`](tests/log_defmt_api) |  |
| [`logic_analyzer`](tests/logic_analyzer) |  |
| [`logic_analyzer_api`](tests/logic_analyzer_api) |  |
| [`node`](examples/node) | Client of the sensor node example device, and the device simulated on a PC over WebSocket |
| [`node_api`](examples/node_api) | API of the sensor node example: a device that tells about itself through the standard library's device contract |
| [`node_device`](examples/node_device) | The sensor node example device: the device contract served once, for a simulated device and a firmware |
| [`nucleo_g0b1re_fixture`](tests/nucleo_g0b1re_fixture) | Checks the frozen nucleo_g0b1re_api fixture, a deployed firmware's API on the stdlib crates, against its old-format snapshots (EVO-70): a compatible stdlib change passes it, a break fails it. |
| [`pin_diag`](tests/pin_diag) |  |
| [`pin_diag_api`](tests/pin_diag_api) |  |
| [`recorder_groups`](tests/recorder_groups) |  |
| [`recorder_groups_api`](tests/recorder_groups_api) |  |
| [`stdlib_evolution`](tests/stdlib_evolution) | Checks every API crate of ww_stdlib against its api_snapshots/ (TOOL-31): one test per crate, kept out of each crate's own Cargo.toml so a narrow feature-set test of theirs never unifies with wire_weaver_evolution's own wide feature needs. |
| [`stdlib_py`](examples/stdlib_py) | Python scripts of the standard library examples, with wire_weaver_py as the `wire_weaver` module |
| [`uart`](examples/uart) | Client of the UART bridge example device, and the device simulated on a PC over WebSocket |
| [`uart_api`](examples/uart_api) |  |
| [`uart_device`](examples/uart_device) | The UART bridge example device: one server for the device simulated on a PC and the firmware of a board |
| [`uid`](tests/uid) |  |
| [`uid_api`](tests/uid_api) |  |
| [`user_info`](tests/user_info) |  |
| [`user_info_api`](tests/user_info_api) |  |
| [`ww_adc`](ww_adc) | Analog input (ADC) data types and remote API: readings, streams, captures |
| [`ww_block`](ww_block) | Read, write and erase a block device (SD card, eMMC, flash) over WireWeaver, writes under a lease |
| [`ww_board_info`](ww_board_info) | PCB/PCBA information (name, revision, etc.) and requesting API |
| [`ww_boot_rom`](ww_boot_rom) | Firmware updates through a chip's boot ROM, following the device there and back: RP2040/RP2350 BOOTSEL (PICOBOOT), STM32 system bootloader (DfuSe) |
| [`ww_bus_slave`](ww_bus_slave) | Device side of the ww_i2c and ww_spi slave modes: register map, answer queue, underrun policies, events |
| [`ww_can_bus`](ww_can_bus) | CAN bus API: configure, send, receive, filters, status, for simple nodes up to analyzers |
| [`ww_counters`](ww_counters) | The device's cnt counters over WireWeaver: raw buffer words, decoded on the host with the ELF |
| [`ww_defmt_logger`](ww_defmt_logger) | defmt global logger for WireWeaver devices: whole frames into a reliable LogDefmt stream, teed to RTT |
| [`ww_dfu`](ww_dfu) | Firmware update data types and API |
| [`ww_firmware_info`](ww_firmware_info) | Firmware information (name, version, git, build time, build id) and last reset record |
| [`ww_gpio`](ww_gpio) | GPIO control data types and remote bridging API |
| [`ww_gpio_hl`](ww_gpio_hl) | High-level wrapper over ww_gpio to control IO on microcontrollers |
| [`ww_i2c`](ww_i2c) | I2C bus data types and remote bridging API |
| [`ww_i2c_hl`](ww_i2c_hl) | embedded-hal I2C (blocking and async) over a remote ww_i2c::I2c master |
| [`ww_indication`](ww_indication) | Device indication (LED, buzzer, ...) control API |
| [`ww_interned`](ww_interned) | Strings sent as an index into the firmware's string table, resolved on the host from its ELF |
| [`ww_log`](ww_log) | Logs of bare metal firmware: defmt frames and text records as reliable streams |
| [`ww_logic_analyzer`](ww_logic_analyzer) | Logic analyzer remote API: triggered captures, streaming, raw and transition encodings |
| [`ww_memory`](ww_memory) | WireWeaver traits for low-level access to memory or registers |
| [`ww_onewire`](ww_onewire) | 1-Wire bus data types and remote API |
| [`ww_pin_diag`](ww_pin_diag) | Raw access to a board's digital points for bring-up and production tests: shorts, pulls, connectivity |
| [`ww_pin_probe`](ww_pin_probe) | Host side of ww_pin_diag: shorts, pulls and floating pins on any WireWeaver device serving PinDiag, plan files |
| [`ww_pwm`](ww_pwm) | PWM output and capture data types and remote API |
| [`ww_recorder`](ww_recorder) | Control a recorder (a logger writing many tracks to an SD card or flash) over WireWeaver |
| [`ww_report`](ww_report) | Device info and bug report of any WireWeaver device: firmware, board, ids, counters, log and last reset decoded with its ELF |
| [`ww_sd`](ww_sd) | Raw SD card access over WireWeaver: registers, init report, raw commands with timing |
| [`ww_signal_generator`](ww_signal_generator) | Signal generator remote API: digital pattern generators replaying analyzer captures, DAC waveforms |
| [`ww_spi`](ww_spi) | SPI data types and remote bridging API |
| [`ww_std_cli`](ww_std_cli) | The ww commands of the WireWeaver standard library APIs: board, counters, dfu, pins, report, and the device parts of info and sync |
| [`ww_uart`](ww_uart) | UART data types and remote bridging API |
| [`ww_uid`](ww_uid) | Device unique ID data types and requesting API |
| [`ww_user_info`](ww_user_info) | Device user name and notes |
<!-- /spirit-level:crates -->

## Using a crate

```toml
[dependencies]
ww_gpio = { git = "https://github.com/vhrdtech/ww_stdlib", default-features = false }
ww_firmware_info = { git = "https://github.com/vhrdtech/ww_stdlib", default-features = false }
```

API crates are `no_std` without their default `std` feature. A firmware takes them with `default-features = false`,
a host with the defaults.

## Documentation

The pages in [`docs/`](docs) describe each crate: what its traits are for, how a device implements them and how a
host uses them. They are published as the Standard library section of the
[WireWeaver book](https://ww.vhrd.tech/std_library/overview/), which assembles them from this repository, so their
links to other parts of the book work there. `FEATURES.md` tracks what is done and what is planned.

## Repository layout

| Path | What |
| --- | --- |
| `ww_*/` | the API crates, helpers and tools |
| `tests/` | an integration-test crate per API with its fixture API crate; the evolution and id checks |
| `examples/` | all_gpio, defmt_log and uart: an API crate and its server and client |
| `examples_mcu/` | board firmware using these APIs |
| `docs/` | the pages of these crates |

`just --list` shows the recipes: `just test`, `just lint`, `just check`, `just save-snapshots`.

## License

MIT, see [LICENSE](LICENSE).
