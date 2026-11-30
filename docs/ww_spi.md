---
level: basic
---

# ww_spi

Part of the [IO trait family](io_family.md). `ww_spi` is a global WireWeaver trait for talking to the SPI devices
on a bus remotely. It runs full-duplex transfers, transactions with CS held across several operations, and plain
writes. It can also watch a bus without taking part, and stand in for a chip on another master's bus
([slave mode](#slave-mode)).

It is `no_std` by default and depends only on `wire_weaver` and `ww_si`. From `ww_si`
come the `Hertz` and `Second` quantity types and the `Fixed`, `Bytes`, `Index` and `Count` typed numbers below.

Add it to a device [[API crate]] with:

```toml
[dependencies]
ww_spi = "0.2"
```

## Traits

`Spi` is one bus: you configure it and run full-duplex transfers, transactions with CS held, and writes. On adapters
with the hardware for it, the [optional](../api/optional_items.md) `monitor` [[stream]] also reports every frame on
the bus. A device with several buses nests it as an [[array]], `ww_impl!(spi[]: ww_spi::Spi)`, monitoring included:

```rust
#[ww_api_root]
trait MyAdapter {
    ww_impl!(spi: ww_spi::Spi);
}

// an adapter without monitoring hardware
ww_codegen!(my_adapter_api::MyAdapter for Server, server = true, omit = ["spi.monitor"]);
```

### `Spi`

```rust
#[ww_trait]
pub trait Spi {
    #[effect(outbound)]
    fn transfer(data: MaxLen<RefVec<'i, u8>, SPI_MAX>) -> Result<MaxLen<RefVec<'i, u8>, SPI_MAX>, SpiError>;

    #[effect(outbound)]
    fn transaction(ops: MaxLen<RefVec<'i, SpiOp<'i>>, MAX_OPS>) -> Result<MaxLen<RefVec<'i, u8>, SPI_MAX>, SpiError>;

    #[effect(outbound)]
    fn write(data: MaxLen<RefVec<'i, u8>, SPI_MAX>) -> Result<(), SpiError>;

    #[effect(read)]
    fn capabilities() -> SpiCapabilities<'i>;

    #[effect(edit)]
    fn configure(config: SpiConfig) -> Result<SpiConfig, SpiError>;

    #[effect(outbound)]
    fn set_cs(active: bool) -> Result<(), SpiError>;

    #[optional]
    #[stream(SpiFrame<'i>, counted)]
    fn monitor(config: SpiMonitorConfig) -> Result<(), SpiError>;
}
```

* `transfer` - full duplex: writes `data`, returns as many bytes as were read. CS is asserted for the call and
  released after (`CsMode::Auto`); with `CsMode::Manual` the bus must already be selected through `set_cs`.
* `transaction` - CS asserted once for every op of `ops`, released at the end; returns the bytes of every
  `SpiOp::Read` and `SpiOp::Transfer`, concatenated in order. This is how a command-then-response exchange (write a
  register address, then read it) stays under one CS assertion instead of two separate `transfer` calls.
* `write` - like `transfer`, ignoring what comes back.
* `capabilities` - frequency range, word sizes, master support, IO levels; see [Types](#types) below. Slave mode is
  in the device's [[introspection]] (the `slave` group) and `slave_capabilities`.
* `configure` - sets the bus in one `SpiConfig`: role, frequency, mode 0-3, bit order, word size, CS mode and IO
  level. It answers with what was actually set. The frequency is the one the hardware settled on, never above what
  was asked. The IO level is the one in effect, and `io_level: None` leaves it as it is. `SpiRole::Disabled`
  releases the pins.
* `set_cs` - asserts or releases CS, only meaningful with `CsMode::Manual`.
* `monitor` - `#[optional]`, a counted [stream function](../api/streams.md#stream-functions) opened with the
  settings that decode frames: mode, bit order, word size and IO level. The host then receives one `SpiFrame`
  per CS assertion seen on the bus, in order, until it closes the [[stream]]. The monitor only listens, and its
  [[stream unit]] is a frame. The [[stream head]] of each [[event]] says when CS was asserted and how many frames the device dropped ([stream delivery](../nomicon/stream_loss.md)). A device
  without monitoring hardware leaves `monitor` out, and a host sees that in the device's introspection.

### Slave mode

A device with the `slave` group of `Spi` ([optional](../api/optional_items.md), left out with
`omit = ["spi.slave"]`) answers another master on its bus:

```rust
#[ww_trait]
pub trait Spi {
    // ...
    #[optional(slave)]
    #[effect(read)]
    fn slave_capabilities() -> SpiSlaveCapabilities;
    #[optional(slave)]
    #[stream(SpiSlaveFrame<'i>, counted)]
    #[effect(outbound)]
    fn slave_frames(config: SpiSlaveConfig) -> Result<(), SpiError>;
    #[optional(slave)]
    #[effect(edit)]
    fn slave_map_write(offset: Index<Byte, u32>, data: MaxLen<RefVec<'i, u8>, SPI_MAX>) -> Result<(), SpiError>;
    #[optional(slave)]
    #[effect(read)]
    fn slave_map_read(offset: Index<Byte, u32>, len: Bytes<u16>) -> Result<MaxLen<RefVec<'i, u8>, SPI_MAX>, SpiError>;
    #[optional(slave)]
    #[credit]
    #[effect(outbound)]
    sink!(slave_answers: MaxLen<RefVec<'i, u8>, SPI_MAX>);
    #[optional(slave)]
    #[effect(edit)]
    fn slave_clear_answers() -> Count<Item, u32>;
}
```

Opening `slave_frames` with a `SpiSlaveConfig` (mode, bit order, word size, IO level, `answers`) starts it, closing
the [[stream]] stops it (MISO released); `transfer`, `transaction` and `write` answer `WrongState` meanwhile. Every frame
comes back as a `SpiSlaveFrame` with what the master sent and what the device answered.

SPI has no clock stretching: the master clocks whenever it likes, so what the device sends has to be ready before CS
goes active. `answers` picks where it comes from:

* `SpiSlaveAnswers::Queue { idle, repeat_last }` - answers the host sends on the `slave_answers` [credit
  sink](../nomicon/sink_credit.md), one per frame (CS assertion). A shorter frame leaves the rest unsent, a longer one
  gets `idle` for the rest. When the host was too slow and no answer is queued as CS goes active, the frame sends
  `idle`. With `repeat_last` it sends the last answer again instead, which suits a status the master polls.
  `SpiSlaveFrame::underrun` reports either case, and an answer that comes during a frame waits for the next one.

  A device with a TX FIFO loads a frame's first bytes before CS goes active, so "queued in time" means there by the
  time it loads them. This mode fits protocols where the master sends a command, waits, and reads the answer in a
  frame of its own. It also fits a master that polls until the answer is there.
* `SpiSlaveAnswers::Registers(SpiRegisters { addr, rw, dummy, idle, len })` - a register map on the
  device, filled and read back with `slave_map_write` / `slave_map_read`. The first `addr` bytes of a frame are
  the address, big-endian. `rw` says from a bit of the first byte whether the frame reads or writes: `ReadOnly`,
  `SetIsRead { bit }` or `ClearIsRead { bit }`, with `bit` a 0-7 `Index`. A read frame clocks `dummy` bytes
  between its address and its data, and a write frame has none.

  The device has to turn the address around into data within a bit time or the dummy bytes. Without dummy bytes
  this works up to `SpiSlaveCapabilities::map_max_freq`, and each dummy byte gives the device 8 more bit times. A
  host update takes effect between two frames.

`SpiSlaveCapabilities` tells the fastest SCK with the queue (`max_freq`), the queue depth, the map size, the widest
address and `map_max_freq` (`None`: no register map).

## Types

* `SpiConfig` - `role: SpiRole`, `freq: Hertz`, `mode: SpiMode`, `bit_order: BitOrder`, `word: Fixed<Bit, One, u8>`,
  `cs: CsMode`, `io_level: Option<Fixed<Volt, Milli, u16>>`; the argument and the answer of `Spi::configure`.
* `SpiMonitorConfig` - `mode`, `bit_order`, `word`, `io_level`: the subset of `SpiConfig` a monitor needs to
  decode frames, the argument of `Spi::monitor`.
* `SpiRole` - `Disabled`, `Master`. Slave mode is `slave_frames`, not a role.
* `SpiSlaveConfig` - `mode`, `bit_order`, `word`, `io_level`, `answers: SpiSlaveAnswers`.
* `SpiSlaveAnswers` - `Queue { idle: u8, repeat_last: bool }` or `Registers(SpiRegisters)`, see
  [slave mode](#slave-mode).
* `SpiRegisters` - `addr: Bytes<u8>`, `rw: SpiRwBit`, `dummy: Bytes<u8>`, `idle: u8`, `len: Bytes<u32>`.
* `SpiRwBit` - `ReadOnly`, `SetIsRead { bit: Index<Bit, u8, Range<0, 7>> }`, `ClearIsRead { bit: Index<Bit, u8, Range<0, 7>> }`.
* `SpiSlaveFrame<'i>` - `end: Second`, `truncated`, `overrun` (the device lost MOSI bytes), `underrun` (no answer was
  queued), `addr: Option<Index<Byte, u32>>`, `mosi` / `miso`.
* `SpiSlaveCapabilities` - `max_freq: Hertz`, `queue_len: Count<Item, u32>`, `map_len: Bytes<u32>`, `max_addr:
  Bytes<u8>`, `map_max_freq: Option<Hertz>`.
* `SpiMode` - `Mode0`..`Mode3`, the usual CPOL/CPHA numbering; `sized`, 2 bits.
* `BitOrder` - `MsbFirst`, `LsbFirst`; `sized`, 1 bit.
* `CsMode` - `Auto` (asserted per transfer/transaction, released after), `Manual` (only `Spi::set_cs`), `None` (not
  driven by this device).
* `SpiOp<'i>` - one operation of a `Spi::transaction`: `Write`, `Read(Bytes<u16>)`, `Transfer`, `Delay(Second)`.
* `SpiFrame<'i>` - one frame seen by `Spi::monitor`: `end: Second` (CS released; asserted is the [[stream head]]'s time),
  `truncated`, `mosi` / `miso: MaxLen<RefVec<'i, u8>, SPI_MAX>`.
* `SpiCapabilities<'i>` - `min_freq` / `max_freq: Hertz`, `min_word` / `max_word: Fixed<Bit, One, u8>`, `master:
  bool`, `io_levels: MaxLen<RefVec<'i, Fixed<Volt, Milli, u16>>, MAX_IO_LEVELS>`, and `io_level_min` /
  `io_level_max: Option<Fixed<Volt, Milli, u16>>` for an adjustable supply. `max_len: Bytes<u16, Range<0, 512>>` is
  the largest transfer this device does, at most `SPI_MAX`.
* `SpiError` - the [common errors](../api/errors.md#common-errors) beside its own `BufferTooBig`; unsized
  (`unib32` [[discriminant]]), [[evolvable]]. Each [[method]] lists the variants it returns (`#[errors]`).

`SPI_MAX` (512 bytes) bounds every transfer, write and the reads of one transaction concatenated; `MAX_OPS` (16)
bounds the operations of one `Spi::transaction`. Both are compatible to raise later, not to lower.
