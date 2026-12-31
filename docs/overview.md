---
level: basic
---

# Standard library crates

The [[standard library]] is a set of crates with ready-made WireWeaver traits and data types. This page lists them by
group, each with its traits and its own page. [Using the standard library](using.md) shows how a device puts them into
its API, and the chapters after it build three devices from them.

Every crate builds without `std` and without a heap; its `std` feature adds the [[owned]] types for host code. The
crates live in three repositories:

- the [[API crates]] in [`ww_stdlib`](https://github.com/vhrdtech/ww_stdlib);
- the base types (`ww_si`, `ww_numeric`, `ww_version`, `ww_error`, `ww_date_time`) and `ww_global` in
  [`ww_base`](https://github.com/vhrdtech/ww_base);
- the framework crates `ww_self`, `ww_client_server` and `ww_timebase` in
  [`wire_weaver`](https://github.com/vhrdtech/wire_weaver).

Each crate has a version of its own. Its name and version are part of the wire contract, so a host recognises a trait
of it on any device.

## I/O { #io }

These traits serve devices that expose IO over the wire: dev boards bridging their pins to a host, USB adapters,
motor controllers and sensor nodes. The [IO trait family](io_family.md) page has the conventions they share. Hosts
query capabilities at run time and make one `configure()` call per bus. The traits share [[common errors]], typed `ww_si`
values and [[counted streams]].

* [`ww_gpio`](ww_gpio.md) — `Bank`, `Pin`: read, drive and reconfigure pins, edge [[events]] as a [[stream]]
* [`ww_uart`](ww_uart.md) — `Uart`: bridge a serial port, optionally watch a link without driving it
* [`ww_can_bus`](ww_can_bus.md) — `Can`, `CanGroup`, `CanTimeTriggered`, `CanXl`: CAN, CAN FD and CAN XL controllers,
  from simple bridges to bus debuggers
* [`ww_i2c`](ww_i2c.md) — `I2c`, `I2cWatch`, `I2cMonitor`: master transfers and bus recovery, autonomous polling, bus
  sniffing
* [`ww_spi`](ww_spi.md) — `Spi`: transfers with CS held across operations, optional bus sniffing
* [`ww_adc`](ww_adc.md) — `Adc`, `AdcStream`, `AdcCapture`: one calibrated reading, continuous streaming, triggered
  block capture
* [`ww_pwm`](ww_pwm.md) — `Pwm`, `PwmCapture`: PWM outputs, pulse and frequency measurement
* [`ww_pixels`](ww_pixels.md) — `PixelStrip`: an addressable pixel strip (WS2812, SK6812): effect, colour, period and
  brightness kept as settings, frames drawn by the host
* [`ww_panel`](ww_panel.md) — `Panels`: control panels that a device or module describes, with live values; read
  from flash without a heap, written as KDL text with `ww_panel_kdl`
* [`ww_onewire`](ww_onewire.md) — `OneWire`: reset, ROM search, addressed transactions, strong pull-up
* [`ww_timebase`](ww_timebase.md) — `Clock`: device time, clock sync (master/slave), time of day (in
  `wire_weaver`)
* [`ww_logic_analyzer`](ww_logic_analyzer.md) — `LogicAnalyzer`, `LogicStream`: timestamped capture of many digital
  channels
* [`ww_signal_generator`](ww_signal_generator.md) — `PatternGenerator`, `WaveformGenerator`: digital pattern
  playback, DAC waveforms
* [`ww_memory`](ww_memory.md) — `Memory8`, `Memory32`: read and write words at addresses, optional watches, for
  register maps and raw memory access
* [`ww_pin_diag`](ww_pin_diag.md) — `PinDiag`: raw access to a board's digital points for bring-up and production
  tests (shorts, pulls, connectivity). The board's rules stay in the firmware, and names are `ww_interned` ids
* [`ww_block`](ww_block.md) — `BlockDevice`: read, CRC, erase and write an SD card, eMMC or flash by block. Writes go
  under a lease that stops the card's own user; a bulk [[sink]] and a read stream are optional
* [`ww_sd`](ww_sd.md) — `SdCard`: an SD card's state, raw registers, init with a per-step report, raw commands with
  response, status bits and timing

## Device contract

Every device implements these crates, whatever it does, so generic tools have one place to look. The
[device contract](device_contract.md) page shows where to put them and how a host finds the firmware's ELF.

* [`ww_firmware_info`](ww_firmware_info.md) — `FirmwareInfo` (name, version, git, build time, [[build id]]),
  `LastReset` (why the device last reset: fault record, stack words, boot count)
* [`ww_board_info`](ww_board_info.md) — `BoardInfo`: PCB series, revision and how the revision was determined
* [`ww_uid`](ww_uid.md) — `Uid`: the unit's unique ids (chip id, MAC, EUI-64, ...)
* [`ww_user_info`](ww_user_info.md) — `UserInfo`: a name and notes the user gives a unit
* [`ww_log`](ww_log.md) — `LogDefmt`, `LogText`: device logging over a [[reliable stream]], raw `defmt` frames or text;
  `ww_defmt_logger` (repo root) is the device side
* [`ww_counters`](ww_counters.md) — `Counters`: the device's `cnt` counters, decoded on the host with the firmware's
  ELF (`ww counters`); [reference](ww_counters_reference.md)
* [`ww_recorder`](ww_recorder.md) — `Recorder`, `Track`: control a logger that writes tracks to an SD card or flash:
  status, card facts, two-step format, recordings, [[recorder markers]], flush settings, counters; [reference](ww_recorder_reference.md)
* [`ww_indication`](ww_indication.md) — `Indication`: LED and buzzer mode, brightness, identify
* [`ww_lifecycle`](ww_lifecycle.md) — `LifecycleInfo`: the last action of a device's armed levels, who has which, and
  what a person chose for each level; `ww_lifecycle_device` is the device side
* [`ww_dfu`](ww_dfu.md) — `UpdateNode`, `BootControl`, `Inventory`, `Stage`, `StageBulk`: firmware updates, A/B or
  in place, step by step or bulk; [reference](ww_dfu_reference.md)

## Data types

Types other crates and your own API build on.

* [`ww_si`](ww_si.md) — `Volt`, `Hertz`, `Second`, ...: physical values with their unit, in whatever number type
  the device picks
* [`ww_error`](ww_error.md) — `CommonError`: the errors every item of every API can return (`Unsupported`, `InUse`,
  `Busy`, ...), beside a crate's own error enum
* [`ww_date_time`](ww_date_time.md) — `DateTime` (ISO 8601, optional time zone and nanoseconds, 32 bits minimum),
  `NaiveDate`, `NaiveTime`
* [`ww_numeric`](ww_numeric.md) — `NumericValue`, `NumericBaseType`, `NumericAnyType`: the number types `ww_si`
  quantities are stored as

## Framework

The code generator and [[introspection]] use these crates; an [[API crate]] rarely depends on them directly.

* [`ww_version`](ww_version.md) — `Version`, `FullVersion` (SemVer, with pre and build strings), `CompactVersion`
  (a global type id and the version numbers): how an API is identified on the wire
* [`ww_client_server`](../nomicon/wire_request.md) — `Request`, `Event`, `Error`: the protocol every generated [[server]] and
  [[client]] speaks underneath a device's own API (in `wire_weaver`)
* [`ww_self`](../nomicon/model_bundle.md) — `ApiBundle`, `ApiLevel`, `Type`, `Value`: WireWeaver's model of an API and its types,
  for introspection and dynamic access (in `wire_weaver`)

`ww_global` (the global type id registry, see [addressing](../nomicon/addressing_paths.md)) lives in `ww_base`; it has no page
of its own.

## Host-side `_hl` crates

These crates put a more ergonomic [[client]] on top of a generated one, for drivers, CLIs and GUIs rather than firmware.

* `ww_gpio_hl` — async, blocking and promise wrappers over `ww_gpio`'s generated client, with embedded-hal digital
  traits ([ww_gpio](ww_gpio.md#embedded-hal-ww_gpio_hl))
* [`ww_i2c_hl`](ww_i2c_hl.md) — embedded-hal I2C (blocking and async) over a remote `ww_i2c::I2c`: stock driver
  crates run unchanged on the host
