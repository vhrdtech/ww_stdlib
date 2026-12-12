---
level: basic
---

# ww_i2c

Part of the [IO trait family](io_family.md). `ww_i2c` is a global WireWeaver trait family for an I2C bus behind a device:
a USB adapter, a dev board, or an instrument. With it a host can:

* configure the bus and run write, read, and transaction calls against a slave address;
* scan the bus, see stuck lines, and recover them;
* make the device a slave that answers another master ([slave mode](#slave-mode));
* let the device poll a few registers on its own ([`I2cWatch`](#i2cwatch));
* watch every transaction on the bus without taking part in it ([`I2cMonitor`](#i2cmonitor)).

The crate is `no_std` by default. It depends only on `wire_weaver` and `ww_si` (for the `Second` and `Volt` reference
types).

Add it to a device API crate with:

```toml
[dependencies]
ww_i2c = "0.1"
```

## Traits

| Trait        | What it is for                                                                          | Who implements it            |
|--------------|------------------------------------------------------------------------------------------|-------------------------------|
| `I2c`        | Configure the bus, write, read, write-read, transactions, scan, bus lines and recovery; optionally a slave. | Every I2C master |
| `I2cWatch`   | Autonomous reads: the device repeats configured reads and reports only changes.          | Adapters that offload polling |
| `I2cMonitor` | Every transaction on the bus as a stream, without taking part in it.                     | Sniffers, debug adapters      |

`I2cMonitor` is its own trait because it is its own function: a sniffer may have no master at all, and most
masters can't sniff. A host finds out what is there through introspection, and what `I2c` supports through
[`I2c::i2c_capabilities`](#i2c).

```rust
--8<-- "tests/book_api/src/lib.rs:i2c_adapter"
```

### `I2c`

The most common call of a register-based sensor driver is a write-read: `i2c_read` with
[`I2cReadKind::RepeatedStart`](#types). It sends the register address out and reads the data in, in one transaction.
Several calls in one round trip are a multi-call of the client, not a method here. Use `i2c_transaction` when the
device itself must do several operations without releasing the bus in between (repeated starts).

```rust
--8<-- "ww_i2c/src/lib.rs:i2c"
```

| Method | What it does |
|---|---|
| `i2c_capabilities` | A static description of what the adapter supports: modes, frequency range, IO levels, buffer sizes, 10-bit addresses, pull-ups, and bus recovery. See `I2cCapabilities` under [Types](#types). |
| `i2c_configure` | Sets the bus mode and, on adapters with level translators, the bus voltage, in one [`I2cConfig`](#types). See [Configuring the bus](#configuring-the-bus). |
| `i2c_write` | Start, address, data, stop. `delay_after` makes the next transfer to the *same* address wait. See [Writes](#writes). |
| `i2c_read` | A plain read, or a register read (write a few bytes, repeated start, read) through [`I2cReadKind`](#types). |
| `i2c_scan` | The 7-bit addresses that acknowledged a one-byte read, ascending. It skips the reserved ranges (`0x00..=0x07`, `0x78..=0x7F`). |
| `i2c_transaction` | Several [`I2cOp`](#types) writes and reads to one address in one transaction, see [Transactions](#transactions). The bytes of all reads come back concatenated, in order. |
| `i2c_lines_state` | The levels of SCL and SDA now. Both are high on an idle bus. |
| `i2c_wiggle_clock` | Bus recovery, see [Recovering a stuck bus](#recovering-a-stuck-bus). |
| `i2c_set_pullups`, `i2c_pullups` | The adapter's own pull-up resistors on SCL and SDA, on adapters that have switchable ones (see `I2cCapabilities::pullups`). |

#### Configuring the bus

For a master, the mode holds the SCL frequency and the clock stretch timeout. A `None` in `I2cConfig` leaves the
level or the timeout as it is. The answer says what was actually set:

* the SCL frequency: the highest the hardware can do that is not above the request, computed from its real timing;
* the stretch timeout in effect;
* the IO level in effect.

#### Writes

`delay_after` on `i2c_write` delays only the next transfer to the same address. An EEPROM page write needs about 5 ms,
and transfers to other addresses go ahead meanwhile.

Empty data is an address-only write, used for probing and the SMBus Quick Command. Adapters with
`I2cCapabilities::zero_length_write` run it; the others answer `CommonError::Unsupported`.

#### Recovering a stuck bus

A line held low on an idle bus has one of three causes: a slave stuck mid-byte, missing or unpowered pull-ups, or a
short. `i2c_lines_state` shows which line it is.

`i2c_wiggle_clock` clocks SCL up to `count` times and stops once SDA is released, then sends a stop. Nine clocks free
any stuck byte. It clocks at the configured SCL frequency, but at most 100 kHz, and returns the line levels
afterwards.

The call works while the bus is disabled, or on a master between transfers. It fails with `CommonError::NoPower` when
the bus has no level to drive: level translators without an IO level, or a bus off while disabled.

A device never frees the bus on its own. A transfer that finds a line held low fails with `BusStuck`, and the host
decides to recover.

### Transactions

Every transfer starts with a start condition and ends with a stop. Inside one call, every operation starts with the
address and its direction bit. All operations but the first come after a repeated start, as Linux's `I2C_RDWR` does
it:

| Call | On the bus |
|---|---|
| `i2c_write(a, [r, d0, d1])` | S a+W r d0 d1 P |
| `i2c_read(a, RepeatedStart { write: [r] }, 2)` | S a+W r Sr a+R x0 x1 P |
| `i2c_transaction(a, [Write([r]), Read(2)])` | S a+W r Sr a+R x0 x1 P (the same) |
| `i2c_transaction(a, [Write([r]), Write([d0, d1])])` | S a+W r Sr a+W d0 d1 P |

The last line is not one longer write. `embedded_hal::i2c::I2c::transaction` merges adjacent operations of the same
direction without a repeated start; `i2c_transaction` doesn't. An EEPROM page write (memory address, then data) is
therefore one `Write` with both. On a real 24Cxx, a repeated start would make the data a new memory address.

A host adapter that implements embedded-hal over `ww_i2c` ([`ww_i2c_hl`](ww_i2c_hl.md)) merges before the call.
Adjacent writes become one `Write`, and adjacent reads one `Read` of the summed length. The adapter then splits the
read bytes again.

`Nack` errors say where the transfer stopped:

* `op` is the operation. It is 0 for `i2c_write` and for a plain read. For a `RepeatedStart` read it is 0 for the
  write part and 1 for the read part. For `i2c_transaction` it is the index into `ops`.
* `at` is the byte on the bus within the operation, counted as `I2cRecord::nack_at` does. `Some(0)` is the address,
  and `Some(n)` the n-th data byte, so `n - 1` bytes went through. `None` means the controller can't tell.

Only writes have data NACKs. In a read, the master itself doesn't acknowledge the last byte, which is no error.

### `I2cWatch`

`I2cWatch` runs autonomous reads: the device repeats configured reads on its own and reports only what the host asked
for. That is every result, a change under a mask, or a mask and value match that starts or stops. The host doesn't
have to poll over the link.

A device that implements `I2cWatch` also implements `I2c`, since it needs a master. Host transactions have priority:
the device runs a watch read only when no host transaction is waiting. Host calls are spliced in between autonomous
ones, so they see no more delay than one watch read.

```rust
--8<-- "ww_i2c/src/watch.rs:i2c_watch"
```

* `watch_add`, `watch_modify`, `watch_remove`, and `watch_list` manage the watch slots, at most
  `I2cWatchCapabilities::max_watches` (see [Types](#types)). Modifying a watch forgets its previous result, so the
  next read is always reported.
* `changes` returns the results as [`I2cWatchEvent`](#types), in the order the watches were read. It is a counted
  stream with a result as its unit, which the host opens by calling it. The event head carries when each read started
  and how many results the device dropped ([stream delivery](../nomicon/stream_loss.md)).

`I2cWatchReport` (part of `I2cWatchConfig`) decides when a result is worth a report:

| Rule | Reported when |
|---|---|
| `Always` | Every read. |
| `Changed { mask }` | `data & mask` differs from the *previous reported* read's. The `mask` is as long as the read; all ones see any change. |
| `Matches { bytes }` | `data[i] & bytes[i].mask == bytes[i].value` for every byte starts or stops being true: an alert bit set, a status reaching a state. |

`Matches` reports a transition, not every read while the match holds. It takes one `I2cMatchByte { mask, value }` per
byte read, two bytes each on the wire. A `mask` of `0x00` ignores that byte.

An error is reported once, when the watch starts to fail. The next successful read is reported whatever the rule.
That recovery read becomes the new baseline, so a later unchanged read goes quiet again. `tests/io_i2c` runs all three
rules and this error and recovery sequence end to end against a mock server.

### `I2cMonitor`

`I2cMonitor` watches the bus without taking part: every transaction becomes one `I2cRecord` on the `records` stream.
`I2cMode::MonitorOnly` does the same in `I2c`, and the `monitor` flag of `I2cMode::Master` watches the adapter's own
transfers too. `I2cMonitor` is for devices that only sniff and implement no `I2c`.

```rust
--8<-- "ww_i2c/src/monitor.rs:i2c_monitor"
```

`records` is a counted [stream function](../api/streams.md#stream-functions). Opening it starts monitoring at
`io_level`, as in `I2cConfig`; the adapter's pull-ups stay as they are, since the watched bus has its own. Closing it
stops monitoring. Its unit is a transaction. The event head carries the time of each start condition and exactly how
many records the device dropped and where ([stream delivery](../nomicon/stream_loss.md)).

### Slave mode

A device with the `slave` group of `I2c` stands in for a chip on another master's bus, at an address of its own. The
group is [optional](../api/optional_items.md) and left out with `omit = ["i2c.slave"]`:

```rust
--8<-- "ww_i2c/src/lib.rs:i2c_slave"
```

Opening `slave_events` with an `I2cSlaveConfig { addr, io_level, answers }` starts the slave. Closing the stream stops
it, and the address is not acknowledged any more. `answers` picks where the bytes of the master's reads come from:

* `I2cSlaveAnswers::Registers { pointer_bytes, len, page, read_only }` is a register map on the device. See
  [The register map](#the-register-map). It suits EEPROMs, sensors, PMICs, and anything else register-based.
* `I2cSlaveAnswers::Queue { empty }` takes answers that the host sends on the `slave_answers` [credit
  sink](../nomicon/sink_credit.md), one per master read. A shorter read leaves the rest unsent, and a longer one gets
  the fill byte. It suits command-response protocols where the host computes each answer.

`slave_events` returns one `I2cSlaveEvent::Transfer` per transaction addressed to the device. It holds what the master
wrote or what the device sent, the register pointer, how many bytes were fill, and how long SCL was held. As soon as
the master reads with no answer queued, the stream returns `I2cSlaveEvent::ReadWaiting`. The write just before it (a
command, a register address) is the previous event. A host that answers live reads the request, computes the answer,
and sends it on `slave_answers`.

#### The register map

The host fills the map and reads it back with `slave_map_write` and `slave_map_read`, before and while the slave runs.
The map works like an EEPROM:

1. The first `pointer_bytes` bytes of each master write set the pointer (big-endian).
2. The rest of the write is stored from the pointer.
3. Reads come from the pointer.
4. Both go up by one per byte and wrap at `len`; writes wrap within their `page`.

The device answers at bus speed with the host out of the loop. A host update takes effect between two master
transactions, never inside one, so the master never reads half of a multi-byte value.

#### When the host is too slow

`I2cSlaveUnderrun` (`empty` above) says what the device does when the master reads and no answer is there:

| Variant | What the device does |
|---|---|
| `Fill(byte)` | Sends `byte` for every byte read (`0xFF` is what a released bus reads). The master never waits. |
| `Stretch { max, fill }` | Holds SCL low until an answer comes, at most `max` per read, then sends `fill` for the rest. The late answer goes to the next read, and `I2cSlaveTransfer::filled` tells the host it was late. |
| `Nack` | Doesn't acknowledge the address while the queue is empty, writes included, as an EEPROM busy with a page write does. A master that polls for an acknowledge gets one once an answer is queued. |

A host answer takes a round trip over the link. That is a few milliseconds on USB full speed, and more on a busy
host; measure it on the device at hand with `I2cSlaveTransfer::stretched`.

The I2C specification puts no limit on stretching, but masters do:

* SMBus devices give up after 25 ms (`tTIMEOUT`).
* Many masters have timeouts of their own.
* Some masters can't be stretched at all: the Raspberry Pi's BCM2835 controller corrupts the transfer.

Use `Stretch` only with a master that takes it, with `max` below its timeout. Use the register map whenever an answer
can be prepared ahead.

`I2cSlaveCapabilities` tells what the slave can do: the map size, the queue depth, and the longest stretch (`None`:
none on demand). It also says whether `Nack` works, whether 10-bit addresses work, and the fastest SCL the slave keeps
up with.

## Addresses

`I2cAddress` is 7-bit (`0x50` for a 24C02 EEPROM, not `0xA0`) or 10-bit, as in the I2C specification and
embedded-hal (`SevenBitAddress`, `TenBitAddress`). `I2cAddress::seven(0x50)` and `I2cAddress::ten(0x350)` both return
`None` above their range.

The address is bit-packed (SW-48, sub-byte fields). A 7-bit address takes **one byte** on the wire, exactly as a
plain `u8` would, and a 10-bit one takes 11 bits (2 bytes). The test suite of `ww_i2c` checks both sizes against a
real `to_ww_bytes()` call.

An adapter without 10-bit support answers `CommonError::Unsupported` (see `I2cCapabilities::ten_bit_addresses`).
`i2c_scan` still only returns 7-bit addresses: a 10-bit scan is rarely useful and would need 1024 single-byte reads.

## Sizes

Every byte buffer is bounded by a constant: `MAX_WRITE_LEN`, `MAX_READ_LEN`, `MAX_WRITE_READ_LEN`, `MAX_OPS`,
`MAX_SCAN`, `MAX_RECORD_LEN`, `MAX_WATCHES`, `MAX_WATCH_LEN`, `MAX_NAME_LEN`, `MAX_IO_LEVELS`, and `MAX_SPEEDS`. A
device so knows at compile time the largest request it has to take and the largest reply it has to build.

A device may support less, and its limits are in `I2cCapabilities` and `I2cWatchCapabilities`. Raising a bound later
is a compatible change; lowering it is not (see [evolution rules](../evolution/rules.md)).

## Time

Every transfer reports when it started and ended (`I2cTransactionTimeRange`). Every monitor record and watch result
reports when it happened, as the time in the event head of its counted stream.

All these times are `ww_si::Second`s of device time: the time since the device's clock started. The device picks the
prefix and number type, usually a `u32` of microseconds. A fixed-width value wraps (a `u32` of µs every 71.6 minutes),
and the host unwraps it. All timestamps of one device come from the same clock, so I2C transfers line up with the
device's other data.

## Types

### Configuration

| Type | Fields and meaning |
|---|---|
| `I2cConfig` | `mode: I2cMode`, `io_level: Option<Volt>`. The argument and the answer of `i2c_configure`. |
| `I2cMode` | `Disabled` (pins released), `Master { speed: Hertz, monitor, stretch_timeout: Option<Second> }`, or `MonitorOnly`. Slave mode is `slave_events`, not a mode. |

The stretch timeout is the longest a slave may hold SCL low at once before the master aborts the transfer with
`ClockStretch`. A device always enforces one, so a stuck SCL never hangs it, and its answer is always `Some`.

### Slave types

| Type | Fields and meaning |
|---|---|
| `I2cSlaveConfig` | `addr: I2cAddress`, `io_level: Option<Volt>`, `answers: I2cSlaveAnswers`. |
| `I2cSlaveAnswers` | `Registers { pointer_bytes: u8, len: u32, page: Option<u16>, read_only: bool }` or `Queue { empty: I2cSlaveUnderrun }`, see [slave mode](#slave-mode). |
| `I2cSlaveUnderrun` | `Fill(u8)`, `Stretch { max: Second, fill: u8 }`, or `Nack`. |
| `I2cSlaveEvent<'i>` | `Transfer(I2cSlaveTransfer)` or `ReadWaiting`. |
| `I2cSlaveTransfer<'i>` | `end: Second`, `read: bool`, `kind: I2cRecordKind`, `pointer: Option<u32>`, `bytes` (bounded by `MAX_RECORD_LEN`), `filled: u16`, `stretched: Option<Second>`. |
| `I2cSlaveCapabilities` | `map_len`, `max_pointer_bytes`, `queue_len`, `max_stretch: Option<Second>`, `nack_when_empty`, `ten_bit_addresses`, `max_freq: Hertz`. |

### Transfers

| Type | Fields and meaning |
|---|---|
| `I2cReadKind<'i>` | `Plain` (start, address+read, `len` bytes, stop) or `RepeatedStart { write }` (start, address+write, `write`, repeated start, address+read, `len` bytes, stop). `write` is bounded by `MAX_WRITE_READ_LEN`. |
| `I2cOp<'i>` | `Write(MaxLen<RefVec<'i, u8>, MAX_WRITE_LEN>)` or `Read(u16)`, one operation of `i2c_transaction`. An empty `Write` works as in `i2c_write`; a `Read(0)` is `InvalidArgument`. |
| `I2cTransactionTimeRange` | `start`, `end: Second` (the start and stop condition). |
| `I2cReadEnvelope<'i>` | `duration: I2cTransactionTimeRange`, `data: MaxLen<RefVec<'i, u8>, MAX_READ_LEN>`. |
| `I2cTransactionResult<'i>` | `duration`, `read` (the bytes of every `I2cOp::Read`, concatenated in order). |
| `I2cLinesState` | `is_scl_high`, `is_sda_high: bool`, `scl`, `sda: Option<Volt>` (the measured level, where the adapter can). |

### Capabilities

`I2cCapabilities<'i>` groups its fields by topic:

| Topic | Fields |
|---|---|
| What it is | `driver_name` (bounded by `MAX_NAME_LEN`), `master_supported`, `monitor_supported` |
| IO level | `io_levels`, `io_level_min`, `io_level_max`, `pullups` |
| Timing | `min_freq`, `max_freq: Hertz`; `speeds`; `stretch_timeout: Option<I2cTimeRange>` |
| Sizes | `max_write_len`, `max_read_len: Bytes<u16, Range<0, 512>>`; `max_write_read_len: Bytes<u8, Range<0, 64>>`; `max_ops: Count<Op, u8, Range<0, 16>>` |
| Features | `ten_bit_addresses`, `zero_length_write`, `bus_recovery` |

`speeds` lists the only SCL frequencies of a controller with a few fixed ones, at most `MAX_SPEEDS`. It is empty when
any frequency between `min_freq` and `max_freq` works. `stretch_timeout` holds the `min` and `max` of the master's
stretch timeout, and is `None` when the timeout can't be changed.

Each size is bounded by its constant and stored in the smallest type that holds it: `MAX_WRITE_LEN`, `MAX_READ_LEN`,
`MAX_WRITE_READ_LEN` (the write part of a `RepeatedStart` read), and `MAX_OPS` (operations per `i2c_transaction`). A
client refuses on decode a device that answers a limit past its constant.

Slave mode is in the device's introspection (the `slave` group) and in `I2cSlaveCapabilities`.

### Watches

| Type | Fields and meaning |
|---|---|
| `I2cWatchCapabilities` | `max_watches: Count<Watch, u16, Range<1, 512>>` (`MAX_WATCHES`), `max_len: Bytes<u8, Range<1, 32>>` (`MAX_WATCH_LEN`), `min_period`. |
| `I2cWatchConfig<'i>` | `addr`, `kind: I2cReadKind<'i>`, `len: Bytes<u8, Range<1, 32>>`, `period: Second`, `report: I2cWatchReport<'i>`. |
| `I2cWatchReport<'i>` | `Always`, `Changed { mask }`, or `Matches { bytes }`, see [`I2cWatch`](#i2cwatch) above. |
| `I2cMatchByte` | `mask`, `value: u8`: one byte of a `Matches` rule; sized, two bytes. |
| `I2cWatchEvent<'i>` | `slot`, `result: Result<MaxLen<RefVec<'i, u8>, MAX_WATCH_LEN>, I2cError>`. |

### Records and errors

| Type | Fields and meaning |
|---|---|
| `I2cRecord<'i>` | `end: Second` (stop or repeated start; the start condition is the head's time), `addr`, `read: bool`, `kind: I2cRecordKind`, `nack_at: Option<u16>`, `bytes` (without the address). |
| `I2cRecordKind` | `Complete`, `RepeatedStart` (the next record continues the transaction), `Truncated` (more than `MAX_RECORD_LEN` bytes), or `BusError`. |
| `I2cError` | The [common errors](../api/errors.md#common-errors), then its own, see [below](#errors). |

`nack_at` is the first byte not acknowledged: `Some(0)` is the address and `Some(n)` is `bytes[n - 1]`.

`I2cError` is unsized (a `unib32` discriminant) and evolvable. Its `Display` comes from the doc lines. Its own
variants are `Nack { op, at }`, `Arbitration`, `Bus`, `Crc`, `Overrun`, `BufferTooBig`, `OutOfWatchSlots`,
`InvalidWatchSlot`, `ClockStretch`, and `BusStuck { scl_low, sda_low }`.

All enums and structs are behind `#[derive_shrink_wrap]` with `owned(feature = "std")` and
`cfg_attr_borrowed(feature = "defmt", derive(defmt::Format))`. Enabling the crate's `std` or `defmt` feature makes
the owned (`*Owned`) variants or `defmt::Format` available.

## Errors

Every trait returns `I2cError`. Its first variants are the [common errors](../api/errors.md#common-errors):
unsupported mode or IO level, invalid argument, in use, wrong state, no power, refused, and timeout. Then come the
errors specific to I2C that a caller acts on:

| Error | What happened | What a caller does |
|---|---|---|
| `Nack { op, at }` | the address (`at: Some(0)`) or a data byte of a write was not acknowledged, see [Transactions](#transactions) | address: not there, or busy (retry an EEPROM in its page write); data: the slave refused the byte or the register |
| `Arbitration` | another master won the bus | retry |
| `Bus` | a start or stop where it doesn't belong | check the wiring, retry |
| `ClockStretch` | a slave held SCL low longer than the master's `stretch_timeout` | raise the timeout for a slow slave, or reset it |
| `BusStuck { scl_low, sda_low }` | a line held low before the start: a slave stuck mid-byte, no pull-ups, a short | `i2c_wiggle_clock`, then check `i2c_lines_state` |
| `CommonError::Timeout` | the call didn't finish within the device's own deadline, e.g. another master kept the bus | retry later |
| `Crc`, `Overrun` | SMBus PEC failed; data came faster than the adapter took it (slave mode) | retry |
| `BufferTooBig` | longer than the device takes | split the transfer |
| `OutOfWatchSlots`, `InvalidWatchSlot` | `I2cWatch` slots | remove a watch; use a slot from `watch_list` |

Each method lists the variants it returns with `#[errors(..)]`, shown in its rustdoc and checked on the client. The
enum is unsized, so a newer device's variant reads as `Unknown(n)` on an older host instead of failing the call.

```rust
--8<-- "tests/io_i2c/src/lib.rs:errors"
```

## Composing into a device API and testing it

A device exposes the traits it implements on its API root, see `tests/io_i2c_api`:

```rust
--8<-- "tests/io_i2c_api/src/lib.rs:root"
```

`tests/io_i2c` runs a mock server that implements all three traits on `ww_device::Server`. It starts through
`tests_common::start_device`, the same in-process harness that `tests/credit_sink` and `tests/streams` use. The mock
simulates a tiny bus of addressable byte registers in a shared `Model`. The generated client drives it through the
real host event loop end to end:

| Tests | What they cover |
|---|---|
| `i2c_write_read_roundtrip`, `i2c_nack_and_zero_length`, `i2c_scan_and_lines` | `I2c` write, read, scan, lines, and pull-ups; the `Nack` and `CommonError::InvalidArgument` (zero length) error paths |
| `i2c_data_nack_names_op_and_byte`, `i2c_clock_stretch_timeout`, `i2c_bus_stuck_until_recovered` | Where a `Nack` happened (operation and byte); the stretch timeout and `ClockStretch`; a stuck bus reported as `BusStuck` until `i2c_wiggle_clock` frees it |
| `i2c_monitor_records_writes_and_reads` | Opening `I2cMonitor::records` turns transactions into `I2cRecord`s on it |
| `i2c_watch_always_reports_every_read`, `i2c_watch_changed_reports_only_on_change`, `i2c_watch_matches_reports_on_transition_only`, `i2c_watch_error_reported_once_then_recovery_always_reports`, `i2c_watch_modify_remove_and_list` | The three `I2cWatchReport` rules, the error once then recovery sequence, and slot management |

No timer drives the watches in the mock, so the test API adds one test-only method, `tick_watches() -> u8`. It runs
one watch-read cycle on demand and returns how many watches reported. A real device runs the same logic from its own
timer.
