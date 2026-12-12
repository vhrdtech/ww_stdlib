---
level: advanced
---

# Being an I2C or SPI slave

A device that implements the `slave` group of [`ww_i2c`](ww_i2c.md#slave-mode) or [`ww_spi`](ww_spi.md#slave-mode)
stands in for a chip on another master's bus. The API fixes what the device answers and when a **host update**, a write
of the host into the register map, applies. It also fixes what happens when the host is too slow and what each
[[slave event]] says. The `ww_bus_slave` crate does all of it, so a firmware only wires its peripheral's interrupts to
it. The crate is `no_std` and sans-IO, and it needs no allocator.

```toml
[dependencies]
ww_bus_slave = "0.5"
```

The examples come from the benchmark firmware `qemu-bus-slave` in `examples_mcu/mcu_qemu`. It runs on a simulated
Cortex-M3 and counts the instructions that each hook takes. Run it from a checkout of the `ww_stdlib` repository with
the recipes of that directory.

## Two sides

`I2cSlave` and `SpiSlave` are plain structs whose `&mut self` functions come in two kinds:

* **Interrupt side**: the peripheral's interrupt routine calls these for every byte. They report an address match, a
  received byte, a byte the master wants and a stop, and for SPI the CS edges.
* **Task side**: the API [[handlers]] call these.
    * `configure` when the `slave_events` or `slave_frames` [[stream]] opens, and `disable` when it closes.
    * `map_write` and `map_read`.
    * `push_answer` for each item of the `slave_answers` [[sink]]. `free_answer_slots` says how many credits the sink
      may give.
    * `clear_answers`.
    * `peek_event`, `pop_event` and `take_dropped`, which move [[slave events]] into the [[counted stream]].

The figure shows the two sides around the engine. A host update waits in the engine until the transfer on the bus
ends, so the master never sees it half applied.

<figure class="vz-figure" markdown="0">
--8<-- "docs/figures/bus_slave_sides.svg"
<figcaption>The interrupt routine and the API handlers meet only in the engine: the register map, the answer queue and the event ring.</figcaption>
</figure>

The firmware decides how the two sides share the engine, usually through a critical-section mutex in a `static`. `new`
is a `const fn`. The engine holds the register map, the answer queue and the ring of slave events, a few kilobytes in
all. It is built in place in that `static` and never passes through the stack. The benchmark keeps four engines this
way, with the sizes as const parameters:

```rust
--8<-- "examples_mcu/mcu_qemu/src/bin/bus_slave.rs:engine"
```

The const parameters set the sizes:

- the bytes of the register map;
- the room for staged host updates, where each update takes 6 bytes more than its data;
- the number of answer slots and their length;
- the number of slave events and the bytes kept for each.

The device reports these sizes in `I2cSlaveCapabilities` or `SpiSlaveCapabilities` (`map_len`, `queue_len`). The
capabilities also carry what the peripheral can do: the stretch limit, `Nack`, 10-bit addresses and the clock.

Times are `DeviceMicros`: `u32` microseconds of the device clock, which wrap around. Slave events carry times in
the same unit.

## I2C

The benchmark configures an engine as an EEPROM-like register map at address `0x50`, with a one-byte register pointer,
256 bytes and a page size of 16:

```rust
--8<-- "examples_mcu/mcu_qemu/src/bin/bus_slave.rs:configure"
```

| Peripheral event | Call |
|---|---|
| Address matched (start or repeated start) | `address(read, now)`; it says whether to acknowledge |
| Byte written by the master | `write(byte, now)` |
| Master reads a byte | `read(now)`: `ReadByte::Byte(b)` to send, or `ReadByte::Stretch` |
| Repeated start reported on its own | `restart(now)` |
| Stop | `stop(now)`, then wake the task |
| Bus error | `bus_error(now)` |

`write` and `read` see the direction themselves when a peripheral reports no address match. The DW_apb_i2c of the RP2040
and RP2350, for example, reports only bytes, `RD_REQ` and `STOP_DET`. A byte of the other direction then ends the
transfer in progress as a repeated start.

* **Stretching.** With `I2cSlaveUnderrun::Stretch`, `read` answers `Stretch` when no answer is queued. It also records
  `I2cSlaveEvent::ReadWaiting`, which the task sends at once. The firmware leaves the TX register empty and arms a timer
  for `stretch_deadline()`; the DW_apb_i2c and STM32 peripherals hold SCL low on their own meanwhile. It calls
  `resume(now)` when the timer fires and after each `push_answer`. `resume` gives the byte to send once the answer is
  there or the limit has passed.
* **`Nack`.** `acks_address()` says whether to acknowledge the address now. On a peripheral that acknowledges by itself,
  the firmware enables the slave address according to it after `configure`, `push_answer` and `stop`.
* **A TX FIFO loaded ahead.** The master may not clock out all the bytes that `read` gave, because it sent a NACK
  earlier. The firmware takes them back with `unsent(n)` before `stop`, so the register pointer and the answer stay
  where the master left them.
* **Host updates** made during a transaction wait for its stop, so a master never reads half of a multi-byte value.
  `map_write` stages them. It answers `Busy` when the staging room is full; try again once `is_idle()` is true.

## SPI

| Peripheral event | Call |
|---|---|
| TX FIFO has room (also before CS goes active) | `miso()`: the byte to load |
| CS asserted | `cs_asserted(now)` |
| Byte received | `mosi(byte)` |
| RX FIFO overflowed | `overrun()` |
| CS released | `cs_released(now)`, then wake the task |

SPI has no clock stretching, so the answer of a transfer must be in the TX FIFO before the master clocks. A transfer
picks its answer at its first `miso()` call, usually right after the previous CS release. An answer queued after that
goes to the next transfer. A firmware that can empty its TX FIFO calls `rewind()` before CS and loads again; the new
answer then goes out in this transfer.

With the register map, the address arrives on MOSI while MISO already runs. A byte loaded before the address is complete
goes out as `idle`. The master's dummy bytes (`SpiRegisters::dummy_bytes`, before read data only) are the time the
device has. With a FIFO `d` bytes deep, `dummy_bytes >= d - 1` gets every data byte right. With fewer, the first data
bytes come out as `idle`, and the map data starts that many bytes in (the record shows what was sent).

Host updates of the map wait for the CS release, as on I2C. A `Busy` `map_write` is tried again after the next release,
which empties the staging room. The engine takes 8-bit words only; `configure` answers `Unsupported` for others.

## Cost per byte

The table gives the instructions per hook call on a Cortex-M3 under QEMU. They are counted with
`examples_mcu/qemu_icount` on the bin `qemu-bus-slave` of `examples_mcu/mcu_qemu`. Each count includes about 10
instructions of the bench loop and the call:

| Case | `opt-level = 3` | `opt-level = "z"` |
|---|---|---|
| I2C register map, master writes, per byte | 69 | 66 |
| I2C register map, master reads, per byte | 58 | 59 |
| I2C answer queue, master reads, per byte | 76 | 82 |
| I2C address + one byte + stop | 194 | 218 |
| SPI register map read frame, `miso` + `mosi` per byte | 96 | 100 |
| SPI answer queue frame, `miso` + `mosi` per byte | 85 | 93 |
| SPI CS asserted + one byte + CS released | 232 | 240 |

At 150 MHz (RP2350), 100 instructions take under a microsecond. An I2C byte at 1 MHz takes 9 µs, so the engine is far
from the limit there. For SPI, the FIFO and the dummy bytes keep up with a fast clock, not the per-byte cost alone.
Instructions are not cycles: measure on the target for the exact time.

## Where to go next

- [`ww_i2c`](ww_i2c.md#slave-mode) and [`ww_spi`](ww_spi.md#slave-mode) list the slave traits, their types and errors.
- [Choosing a device](../advanced/choosing_a_device.md) starts the part on tools: naming the devices of a test rack so
  that a script reaches the same one every time.
