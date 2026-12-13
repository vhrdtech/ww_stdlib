# ww_bus_slave changelog

## Unreleased

## [0.8.0] - 2026-12-13

### Breaking

- Hooks take `now: DeviceMicros` and `stretch_deadline` returns one; wrap a timer count with `DeviceMicros::from_raw`.
- `From<ConfigError>` and `From<MapError>` are for `wire_weaver::Error<'static, E, D>` with any common-error detail type `D` (STD-139).
- `From<ConfigError>` and `From<MapError>` are for `wire_weaver::Error<'static, ww_i2c::I2cError>` / `ww_spi::SpiError` (STD-16): `Busy` and `Unsupported` map to the common error, `BufferTooBig` to the API's.

### Fixes

- The count of fill bytes of one I2C read stops at 65535 instead of overflowing.
- Follows `ww_i2c`'s typed numbers: `I2cSlave::configure` reads `pointer_bytes` / `len` /
  `page` through `.get()`, `peek_event`'s `I2cSlaveTransfer` wraps `pointer` / `filled` back into their wire
  types. The engine's own `map_write` / `map_read` / `clear_answers` stay plain `u32`.

### Features

- New crate (SRV-26): the device side of the `ww_i2c` / `ww_spi` slave modes (STD-35), no_std, sans-IO, no alloc.
  `I2cSlave` and `SpiSlave` are built in place in a `static` (`const fn new`, sizes as const parameters). Byte-level
  hooks from the firmware's interrupt handler drive them. The task side configures them, updates the map, queues
  answers and drains events.
  - `I2cSlave`:
    - The register map (`pointer_bytes` big-endian, auto-increment, wrap at `len`, page wrap on writes, `read_only`),
      with host updates staged during a transaction and applied at its stop.
    - The answer queue, one answer per master read, with `I2cSlaveUnderrun::Fill`, `Stretch { max }`
      (`ReadByte::Stretch`, `stretch_deadline`, `resume`, `I2cSlaveEvent::ReadWaiting` at once) and `Nack`
      (`acks_address`).
    - `unsent` for bytes loaded into a TX FIFO the master didn't take.
    - One `I2cSlaveTransfer` per transfer (repeated start, truncated, bus error, fill count, stretch time) through
      `peek_event` / `pop_event`, losses through `take_dropped`.
  - `SpiSlave`:
    - Frame answers from the queue (`idle`, `repeat_last`, `underrun`) or the register map laid out by `SpiRegisters`
      (address bytes, `rw` bit, dummy bytes before read data, wrap at `len`).
    - `miso` callable ahead of CS for a TX FIFO, `rewind` for a FIFO the firmware emptied.
    - One `SpiSlaveFrame` per CS assertion.
  - `ConfigError` and `MapError` convert into `I2cError` / `SpiError`.
