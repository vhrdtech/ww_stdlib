## Unreleased

## [0.3.0] - 2026-12-23

### Changed

- **Breaking:** takes exact_units 0.2.0 (was 0.1.2); the API snapshot's type signatures follow it, same wire.

### Fixes

- `I2c` error lists name `NoPower` (`i2c_configure`), `NoPower` and `InUse` (`i2c_set_pullups`) and `Refused` (transfers, `i2c_wiggle_clock`); same wire.

## [0.2.1] - 2026-12-20

### Fixes

- Takes exact_units 0.1.2 (was 0.1.1); the API snapshot's type signatures follow it, same wire.

### Features

- `I2cLocal`, `I2cMonitorLocal`, `I2cWatchLocal` behind feature `local`: the traits as local Rust traits for in-process adapters (CLT-58).

## [0.2.0] - 2026-12-13

Draft of the IO trait family (STD-13), under review; not published yet, so no version bump.

### Breaking

- The `MAX_*_LEN` limits are `Bytes<u16>` (were `usize`): take the number with `.get()`; same wire.
- `MAX_OPS` is a `Count<Op, u8>`, `MAX_WATCHES` a `Count<Watch, u16>` (were `usize`); same wire.
- `I2cSlaveAnswers::Registers::pointer_bytes` is `pointer_len`, `I2cSlaveCapabilities::max_pointer_bytes` is `max_pointer_len`; same wire.
- Wire `w3.0` (STD-16): `I2cError` lost its `Common` variant and its lifetime (no `I2cErrorOwned`); handlers return `Result<T, wire_weaver::Error<'_, I2cError>>`, clients get a common error as `CallError::Common`.
- Depends on `ww_api` instead of `wire_weaver` (API-68): the crate no longer pulls the runtime in; `std`/`defmt` forward to `ww_api`.
- Capability limits bounded by their consts, wire line `w2.0` (EVO-72):
  - Each limit documented "at most `MAX_..`" carries that const as its `Range` bound, in the smallest storage that
    holds it. A value past it is refused on decode.
  - `I2cCapabilities::max_write_len` / `max_read_len` are `Bytes<u16, Range<0, { MAX_WRITE_LEN as i64 }>>` and the same
    with `MAX_READ_LEN`.
  - `max_write_read_len` is `Bytes<u8, Range<0, { MAX_WRITE_READ_LEN as i64 }>>` (was `u16`).
  - `max_ops` is `Count<Op, u8, Range<0, { MAX_OPS as i64 }>>` (was `u16`).
  - `I2cWatchCapabilities::max_watches` is `Count<Watch, u16, Range<1, { MAX_WATCHES as i64 }>>` (was `Count<Item,
    u32>`), with the new counted unit `Watch`.
  - `max_len` and `I2cWatchConfig::len` are `Bytes<u8, Range<1, { MAX_WATCH_LEN as i64 }>>` (were `u16`; a zero-length
    watch is refused now).
  - Build them with `Bytes::<u16, _>::bounded(n)` / `Count::<_, u8, _>::bounded(n)` or `try_new`.
  - The narrower storages change the bytes, hence the new line. The crate was never published and stays 0.1.0. Its
    0.1.0 snapshot is saved again in place. The replaced definitions are under `api_snapshots/superseded/`.
  - Tests: `capabilities_round_trip` (a `max_ops` past `MAX_OPS` refused on decode),
    `watch_limits_are_bounded_by_their_consts`.
- Typed numbers (AGENTS.md): byte lengths, offsets, the operation index and watch slots are no
  longer bare integers. Wire-compatible (transparent wrappers of the same `T`), Rust-breaking only.
    - Byte lengths and sizes are `ww_si::Bytes<T>`: `I2c::i2c_read`'s `len`, `I2cOp::Read`, `I2cWatchConfig::len`,
      `I2cWatchCapabilities::max_len`, `I2cSlaveTransfer::filled`, `I2cCapabilities::max_write_len` /
      `max_read_len` / `max_write_read_len`, `I2cSlaveCapabilities::map_len` / `max_pointer_bytes`,
      `I2cSlaveAnswers::Registers`'s `pointer_bytes` / `len` / `page`.
    - Byte offsets are `ww_si::Index<ww_si::units::Byte, T>`: `I2c::slave_map_write` / `slave_map_read`'s `offset`,
      `I2cSlaveTransfer::pointer`, `I2cError::Nack::at`, `I2cRecord::nack_at` (`Some(Index::new(0))` is still the
      address byte).
    - `I2cError::Nack::op` is `Index<Op, u8>` and `I2cCapabilities::max_ops` is `Count<Op, u16>`. `Op` is a new marker
      of this crate (`ww_si::unit!`, a distinguished base). It counts the operations of one `I2c::i2c_transaction` the
      same way `I2cError::Nack`'s doc already described them.
    - Counts are `ww_si::Count<T, ..>`: `I2c::i2c_wiggle_clock`'s `count` is `Count<Cycle, u8>`,
      `I2cWatch::slave_clear_answers` and `I2cWatchCapabilities::max_watches` / `I2cSlaveCapabilities::queue_len`
      are `Count<Item, u32>`.
    - `I2cWatch::watch_add` returns a new `WatchSlot(u32)` (`transparent`, same bytes as the old bare `u32`),
      taken by `watch_modify`, `watch_remove`, listed by `watch_list` and named by `I2cWatchEvent::slot`.
    - `I2c::i2c_scan` returns `RefVec<I2cAddress>` instead of `RefVec<u8>`: every address it finds is the
      one-byte `Seven` variant, so the bytes are unchanged (checked by a conformance-style test, not assumed).
    - `ww_i2c_hl::I2cMaster`, `I2cLimits` and `Error` adapt: `I2cLimits` stays plain `u16` for `embedded-hal`
      (`From<&I2cCapabilitiesOwned>` now reads the typed fields with `.get()`).
    - Needs `ww_si` features `information` and `counting` (added to this crate's `Cargo.toml`).

- Master errors and limits (STD-52), breaking on the wire and in Rust (nothing released or deployed yet):
    - `I2cError::Nack` is `Nack { op: u8, at: Option<u16> }`. `op` is the operation (`0` for `i2c_write` and a plain
      read, `0`/`1` for the write/read part of a `RepeatedStart` read, the index into `ops` for `i2c_transaction`).
      `at` is what was not acknowledged, counted as `I2cRecord::nack_at`: `Some(0)` the address, `Some(n)` the n-th
      data byte, `None` unknown. Match `Nack { .. }`, build it with both fields.
    - `I2cMode::Master` gets `stretch_timeout: Option<Second>`: the longest a slave may hold SCL low at once before
      `I2cError::ClockStretch`. `None` leaves it as it is, the answer of `i2c_configure` always has the limit in
      effect (a device always enforces one).
    - `I2cCapabilities` is regrouped by topic (what it is, IO level, timing, sizes, features). Its sizes
      `max_write_len` / `max_read_len` are `u16` (was `u32`, like every other length in the crate). It gains `speeds`,
      `stretch_timeout: Option<I2cTimeRange>` (new type, `min` / `max`), `max_write_read_len`, `max_ops` and
      `zero_length_write` (below). Callers: update struct literals.
    - `I2cSlaveCapabilities::ten_bit_address` is `ten_bit_addresses`, as in `I2cCapabilities`.
    - Callers to adapt: usb_io_fw (`b200_board::slots::i2c`, the simulator in `b200_usb_io_client`, the firmware's
      `api/i2c.rs`) and typec_dongle (`donguru_api`, `fw/donguru/src/ww/i2c.rs`, `donguru-core` mock server).

- `I2cMode::Slave` and `I2cCapabilities::slave_supported` are removed (STD-35). Slave mode is the new `slave` group of
  `I2c` (below), opened with `I2c::slave_events`. Whether a device has it is in its introspection and
  `I2c::slave_capabilities`. `I2cMode::MonitorOnly` moves to discriminant 2.

- `I2cError<'i>`: the first variant is `#[common] Common(CommonError<'i>)` (STD-16):
  - `Unsupported`, `InvalidArgument`, `InUse`, `Busy`, `WrongState`, `NoPower`, `Refused`, `Timeout` come from
    `ww_error::CommonError` instead of the crate's `UnsupportedMode`, `WrongMode`, `UnsupportedSpeed`,
    `MalformedRequest`, `UnsupportedIoLevel`, `Timeout`, `ZeroLengthTransfer`, `InUse`, `NoIoLevel`, `Refused`,
    `Unsupported`.
  - `OutOfCycleSlots` / `InvalidCycleSlot` are `OutOfWatchSlots` / `InvalidWatchSlot`.
  - It is no longer `self_describing` (newer variants read as `Unknown(n)`).
  - It carries a lifetime (`I2cErrorOwned` on hosts) and has `Display` from its doc lines.
  - Every method lists its variants with `#[errors(..)]`.
  - Devices return `CommonError::Unsupported.into()` (or `?` a helper returning `CommonError`).
- `i2c_configure(config: I2cConfig) -> Result<I2cConfig, I2cError>` takes `I2cConfig { mode, io_level }` instead of two
  arguments. It answers what was actually set (the SCL frequency inside the mode, the IO level in effect) instead of a
  bare frequency (STD-13).
- `I2cWatchReport::Matches { bytes }` holds one `I2cMatchByte { mask, value }` per byte read (a `sized` pair, two
  bytes) instead of two parallel `mask` and `value` vectors that had to be the same length.
- `I2cWatch` holds up to `MAX_WATCHES = 512` watches (was 16): `I2cWatchCapabilities::max_watches` is a `u32`, and
  slots are `u32` in `watch_add`, `watch_modify`, `watch_remove`, `watch_list` and `I2cWatchEvent::slot`.
- Frequencies are `ww_si::Hertz` (STD-13): `I2cMode::Master { speed, .. }` instead of `speed_hz: u32`,
  `i2c_configure` returns the actual `Hertz`, `I2cCapabilities::min_freq` / `max_freq` instead of
  `min_frequency_hz` / `max_frequency_hz`. `I2cMode` is no longer `self_describing` (it holds a `Hertz`) and gets
  `Unknown(u32)`.
- Addresses are `I2cAddress { Seven(u8), Ten(u16) }` instead of `u8` (10-bit addressing; `From<u8>` gives the
  7-bit one).
- `i2c_configure` takes `io_level: Option<Volt>` instead of `io_level_mv: u16` (`None` leaves the level as it is).
- `i2c_write` data and `i2c_scan` results are `MaxLen<RefVec<'i, u8>, N>` instead of `Vec<u8>` (`MAX_WRITE_LEN`,
  `MAX_SCAN`), so a `no_alloc` device can serve them; `I2cReadKind::RepeatedStart::write` is bounded too.
- `delay_after` is `Option<Second>` instead of a `u32` without a unit.
- `RawTimestamp` is gone: `I2cTransactionTimeRange` holds `ww_si::Second` device time.
- `I2cError` gains `InUse`, `NoIoLevel`, `Refused`, `Unsupported`.
- `I2cReadKind` (and the new `I2cOp`, `I2cWatchReport`, `I2cRecordKind`) get `Unknown(u32)` from
  `derive_shrink_wrap` (SW-47): a variant from a newer version of this crate is read into it instead of failing.
  Exhaustive matches need an `Unknown(_)` arm; a device answers it with `I2cError::Unsupported`. Same wire.
- `I2cCapabilities` lists IO levels as `Volt`s, bounds `driver_name`, adds `ten_bit_addresses`, `pullups`,
  `bus_recovery`.

### Features

- `I2c`, `I2cWatch`: items declare what they do with `#[effect(..)]` (API-58).
- Master errors and limits (STD-52), besides the breaking changes above:
    - `I2cError::ClockStretch`: a slave held SCL low longer than the master's `stretch_timeout`.
    - `I2cError::BusStuck { scl_low, sda_low }`: a line held low before the start. Devices don't recover on their own.
      `i2c_wiggle_clock` does, on request, clocking at the bus speed (at most 100 kHz) until SDA is released. It
      answers `Common(NoPower)` when the bus has no level to drive. `Common(Timeout)` is now only the call's own
      deadline (e.g. another master holds the bus).
    - `I2cCapabilities::speeds` (a controller's fixed SCL frequencies, `MAX_SPEEDS`), `stretch_timeout`,
      `max_write_read_len`, `max_ops`, `zero_length_write` (address-only writes; `Unsupported` without).
    - Stated semantics:
      - `i2c_transaction` puts a repeated start and the address before every operation (Linux `I2C_RDWR`). It does not
        merge adjacent operations as embedded-hal does (docs say how an embedded-hal adapter merges).
      - `i2c_configure` answers the highest SCL the hardware can do that is not above the request.
      - A data NACK only happens on writes.
      - `i2c_scan` lists `Arbitration`.
      - `i2c_write` / `i2c_read` / `i2c_transaction` / `i2c_scan` list `ClockStretch` and `BusStuck` in `#[errors]`.
    - Tests: round trips of the new error, mode and capabilities shapes in `ww_i2c`. `tests/io_i2c` covers it end to
      end (data NACK in a transaction, stretch timeout, stuck bus and recovery).

- `I2c` is `#[claim(exclusive)]` (SRV-34): a client can claim a controller through the hub. Wire compatible, only the introspection data changes.
- Slave mode (STD-35): an `#[optional(slave)]` group in `I2c` (`omit = ["i2c.slave"]` without it).
  - `slave_events(I2cSlaveConfig)` is a counted stream function. Opening it makes the device a slave at
    `I2cSlaveConfig::addr`.
  - It reports every transaction as `I2cSlaveEvent::Transfer(I2cSlaveTransfer)` (bytes, register pointer, fill bytes,
    stretch time) and `I2cSlaveEvent::ReadWaiting` when the master waits for an answer.
  - Answers come from a register map (`I2cSlaveAnswers::Registers`, filled with `slave_map_write`, read with
    `slave_map_read`) or from the `slave_answers` credit sink (`I2cSlaveAnswers::Queue`, cleared with
    `slave_clear_answers`).
  - `I2cSlaveUnderrun` (`Fill`, `Stretch { max, fill }`, `Nack`) covers a host that is too slow.
  - `slave_capabilities` answers `I2cSlaveCapabilities`.
  - The crate docs explain the limits of clock stretching.

- `I2cMonitor::records` lists its errors with `#[errors(..)]` (API-32) instead of a hand-written `# Errors` note.
  Stream functions and properties can now carry one. Rustdoc, introspection and the client's warning about an unlisted
  error see it.
- `I2c::i2c_transaction`: several reads and writes to one address with repeated starts (embedded-hal style).
- `I2c::i2c_lines_state`, `i2c_wiggle_clock` (free a stuck bus), `i2c_set_pullups`, `i2c_pullups`.
- `I2cMonitor` trait: `records(io_level)`, a counted stream function (API-31) with one `I2cRecord` per transaction;
  the start condition's time and dropped records are in the event head.
- `I2cWatch::changes` is a counted stream (API-31): each result's read time and dropped results are in the event
  head, `I2cWatchEvent` holds only the slot and the result.
- Crate and method docs, with an `# Errors` section per method.
- End-to-end test pair `tests/io_i2c` + `tests/io_i2c_api` (STD-13 fill-in). A mock server on `ww_device::Server`
  exercises `I2c`, `I2cWatch` (all three `I2cWatchReport` rules plus the error-once-then-recovery sequence) and
  `I2cMonitor`. A unit test checks `I2cAddress::seven`/`::ten` wire sizes (1 and 2 bytes). Docs page
  `docs/std_library/ww_i2c.md`.
- Wire version `w1.0` of its own (EVO-26), in `Cargo.toml` as `[package.metadata.wire_weaver] wire = "w1.0"`. `#[since]` in this crate names its revisions. A Rust-only break of the crate no longer touches the wire line of the APIs using it. The snapshot carries it (`wire`, `ext_wire`), so its hash changed.

### Miscellaneous Tasks

- The API snapshot is re-saved after the split into topic modules: the same traits and types, in source order only.
- Split the single `lib.rs` into topic modules (`error`, `monitor`, `watch`), each re-exported at the crate root so
  every public path stays the same; `ww api check` reports no change. `I2cCapabilities` and the transaction types stay
  in `lib.rs` next to the `I2c` trait. Their `MaxLen`/`Range` bounds share its size consts (`MAX_WRITE_LEN`,
  `MAX_READ_LEN`, `MAX_WRITE_READ_LEN`, `MAX_OPS`). Such a bound's const must live in the same file as its use.
