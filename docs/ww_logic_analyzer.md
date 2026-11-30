---
level: advanced
---

# ww_logic_analyzer

The [chapter on captures](logic_capture.md) walks through one capture; this page lists every type.

`ww_logic_analyzer` is the logic analyzer of the [IO trait family](io_family.md). It captures many digital channels with timestamps on one common time base. It suits anything from an MCU with a GPIO port that DMA can read, or a PIO, up to a dedicated analyzer. The crate is `no_std` by default. It depends on `wire_weaver`, `ww_si` (`Hertz`, `Second`, `Volt`), `ww_gpio` (`Level`) and `ww_i2c` (`I2cAddress`, for a protocol trigger stage).

Add it to the dependencies of an [[API crate]]:

```toml
[dependencies]
ww_logic_analyzer = "0.1"
```

The crate sits next to [`ww_gpio`](ww_gpio.md) rather than inside it, because GPIO has no timing: one pin, one call. Here timing is the whole point, since every sample of every channel lands on one grid. Protocol decoding (UART, I2C, SPI or CAN on top of the captured edges) stays on the host. A device that decodes a protocol itself implements that protocol's own monitor instead: `Uart::monitor`, `I2cMonitor` or `Spi::monitor`.

## Traits

A device with only capture memory implements `LogicAnalyzer`. A device that can also send samples over a [[stream]] while it samples adds `LogicStream`. Both follow the conventions of the [IO trait family](io_family.md).

### `LogicAnalyzer`

`LogicAnalyzer` captures into device RAM after a trigger, and the host reads the data out afterwards. It has the shape of `ww_adc::AdcCapture`: arm with a configuration, poll the status, read the data out, abort.

```rust
--8<-- "ww_logic_analyzer/src/lib.rs:analyzer"
```

* `capabilities` - channels, rates, memory, storage and read encodings, and which triggers work (`TriggerCapabilities`).
* `capture` - arms a capture and returns what it actually set. It replaces the previous capture and its data. With `Trigger::Now` it starts at once. Otherwise it samples `pre_trigger` samples continuously, waits for the trigger, then takes the rest.
* `rearm` - arms again with the last configuration, for repeated captures of the same signal without sending the configuration again.
* `status` - `Idle`, `Armed`, `Triggered { t }`, or `Done { t_first, trigger_at, samples }` once the data is ready. A host polls it until `Done`.
* `read_raw` - the samples of a sample range as raw words, at most `MAX_READ_LEN` bytes. It answers `CommonError::WrongState` before a capture is done and `CommonError::InvalidArgument` outside the capture. It answers `CommonError::Unsupported` when the device keeps only transitions.
* `read_transitions` - the edges of one channel from a sample index on, up to `MAX_EDGES` or a full reply. `TransitionsChunk::scanned_to` says where the next call starts. The errors are those of `read_raw`, plus `LaError::NoSuchChannel`.
* `abort` - stops an armed or running capture and drops its data.

Reads count samples, not bytes, and each encoding has its own call. A byte offset means nothing for transitions, whose size depends on the signal. `read_transitions` reads one channel, which is the cheapest shape for the device: one bit of every raw word, one pass and a small index buffer. It also lets a host fetch only the channels it shows. A host that wants every channel sends one call per channel in one multi-call.

The device chooses how it stores a capture (`LaCapabilities::storage`), as raw words or as transitions. The storage does not limit the read: a capture in either storage reads back in every encoding the device lists.

### `LogicStream`

`LogicStream` samples continuously and sends the samples while the link keeps up:

```rust
--8<-- "ww_logic_analyzer/src/lib.rs:stream"
```

* `data` - a counted [stream function](../api/streams.md#stream-functions). The host opens the [[stream]] with channels, rate and encoding, and gets back what the device set or an `LaError`. Then it receives the samples in pieces as they fill. Closing the stream stops sampling, and opening it again restarts it with the new configuration.
* `stream_capabilities` - the highest raw rate for each channel count that the link carries, and the highest rate with `Transitions`. That second rate depends on how many edges per second fit the link, not on the sample rate.

Each piece is a **chunk**: one `RawChunk`, or one `TransitionsChunk` per channel. The chunk is the [[stream unit]] of `data`. The [[stream head]] of each [[event]] says how many chunks the device dropped and where ([stream delivery](../nomicon/stream_loss.md)). The sample range of each chunk (`RawChunk::first`, `TransitionsChunk::from`) tells which samples it covers. The head's `t` is the device time of a chunk's first sample.

## Encodings

Both traits share two encodings with the pattern [[sink]] of `ww_signal_generator`, so a capture replays without conversion:

* **`Encoding::Raw`**, [`RawChunk`] - every sample, as a word of `RawLayout::width` bits. The width is 1, 2, 4, 8, 16 or 32, the smallest that holds the channel count. Bit `i` of a word is the `i`-th channel of the configuration's channel list. Words narrower than a byte pack from bit 0 of a byte, and wider words are little-endian. A DMA transfer from a GPIO port produces exactly this, with no CPU work.
* **`Encoding::Transitions`**, [`TransitionsChunk`] - per channel, its level at the start of the range and the sample indices where it toggles, as a `Series<u32>`. A steady clock costs a few bytes per chunk, and a quiet channel almost nothing: its start level and an empty list. The edge rate therefore limits a [[stream]], not the sample rate. A busy signal sampled fast for clean edge timing costs the same as at a low rate.

Sample indices are `u32`. They count from the first sample of a capture, or from the start of a [[stream session]]. In a stream they wrap, and the host unwraps them, as with any timestamp of fixed width in the family.

## Triggers

```rust
--8<-- "ww_logic_analyzer/src/lib.rs:trigger"
```

The device checks the stages of `Trigger::Stages` in order, each one after the one before, and the capture triggers when the last one holds. One `TriggerStage::Pattern` combines level, edge and pattern conditions on several channels at once. Each condition is a `ChannelCondition { channel, when: Condition }`, where `Condition` is `Low`, `High`, `Rising`, `Falling` or `AnyEdge`. A level trigger is one condition `High`, and an edge trigger is one condition `Rising`.

`TriggerCapabilities` says how many stages and conditions a device supports. Zero stages means that only `Now`, and maybe `External`, work.

Three protocol stages match a decoded [[stream]] next to the capture, and decode only as much as the match needs:

* `TriggerStage::UartByte` matches a UART frame against a value under a mask. It fires at the stop bit.
* `TriggerStage::I2cAddress` matches an address byte of a read, a write or either. It fires at the ACK bit.
* `TriggerStage::SpiFirstByte` matches the first byte after CS goes low. It fires at the last bit of that byte.

They combine with patterns and with each other like any other stage. `TriggerCapabilities` lists which protocol stages a device supports.

`CaptureConfig::trigger_out` pulses the device's trigger output when the capture triggers. Another analyzer, a scope, or a `ww_signal_generator::PatternGenerator` on another device can then start on the same edge (`Start::External`). For anything less exact than a sample, two devices synchronized through `ww_timebase::Clock::configure_sync` line their captures up on the shared time base.

## Types

* `LaCapabilities<'i>` - `channels: MaxLen<RefVec<'i, ChannelInfo<'i>>, MAX_CHANNELS>`, `rates: MaxLen<RefVec<'i, RateLimit>, MAX_RATE_LIMITS>` (the highest rate per channel count), `memory: u32`, `storage: Encoding`, `raw` / `transitions: bool` (which encodings reads give), `trigger: TriggerCapabilities`.
* `ChannelInfo<'i>` - `name`, `gpio_pin: Option<u8>` (the same pin's index in the device's `ww_gpio::Bank`), `threshold: Option<VoltRange>` (when the input threshold is adjustable).
* `RateLimit` - `channels: u8`, `max_rate: Hertz`.
* `TriggerCapabilities` - `max_stages: u8`, `max_conditions: u8`, `edges: bool`, `uart_byte` / `i2c_address` / `spi_first_byte: bool`, `external: bool`, `trigger_out: bool`.
* `CaptureConfig<'i>` - `channels: MaxLen<RefVec<'i, u8>, MAX_CHANNELS>`, `rate: Hertz`, `samples: u32` (the total, `pre_trigger` included), `pre_trigger: u32`, `trigger: Trigger<'i>`, `threshold: Option<Volt>`, `trigger_out: bool`.
* `CaptureActual` - `rate: Hertz`, `samples: u32` (the memory may hold fewer than asked at this channel count), `layout: RawLayout`.
* `CaptureStatus` - `Idle`, `Armed`, `Triggered { t: Second }`, `Done { t_first: Second, trigger_at: Option<u32>, samples: u32 }`; `sized`, with a `unib32` [[discriminant]].
* `SampleRange` - `first: u32`, `count: u32`.
* `RawLayout` - `width: u8`.
* `RawChunk<'i>` - `first: u32`, `samples: u32`, `data: MaxLen<RefVec<'i, u8>, MAX_READ_LEN>`.
* `TransitionsChunk<'i>` - `channel: u8`, `level: Level`, `from: u32`, `scanned_to: u32`, `edges: Series<'i, u32>` (ascending, at most `MAX_EDGES`, at most 610 bytes).
* `StreamChunk<'i>` - `Raw(RawChunk<'i>)` or `Transitions(TransitionsChunk<'i>)`.
* `StreamCapabilities<'i>` - `raw_rates: MaxLen<RefVec<'i, RateLimit>, MAX_RATE_LIMITS>`, `transitions_rate: Option<Hertz>`.
* `StreamConfig<'i>` - `channels`, `rate: Hertz`, `encoding: Encoding`, `flush_interval: Option<Second>`, `threshold: Option<Volt>`.
* `StreamActual` - `rate: Hertz`, `layout: RawLayout`.
* `Trigger<'i>`, `TriggerStage<'i>`, `ChannelCondition`, `Condition`, `Edge` - see [Triggers](#triggers).
* `LaError` - `NoSuchChannel`, beside the [common errors](../api/errors.md#common-errors). It is unsized and [[evolvable]], with a `unib32` discriminant, and both traits share it. On a device with one sampler, `Busy` means that a [[stream]] runs while a capture is asked for, or the other way round.

Every enum and struct derives `#[derive_shrink_wrap]` with `owned(feature = "std")` and `cfg_attr_borrowed(feature = "defmt", derive(defmt::Format))`. The crate's `std` feature therefore turns on the [[owned]] `*Owned` variants, and its `defmt` feature turns on `defmt::Format`.

## Composing into a device API

```rust
--8<-- "tests/logic_analyzer_api/src/lib.rs:api"
```

`ChannelInfo::gpio_pin` names the same pin's index in the device's own `ww_gpio::Bank::pin`. A host or a generic tool can then show which channel of the logic analyzer is which GPIO pin.

A `ww_signal_generator::PatternGenerator` on the same or another device replays a capture directly. It accepts the `StreamChunk` encodings that this crate produces. A host reads a capture out in an encoding that the generator lists, and feeds the chunks straight to its pattern [[sink]]. See [`ww_signal_generator`](ww_signal_generator.md).
