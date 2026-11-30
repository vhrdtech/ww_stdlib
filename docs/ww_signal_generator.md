---
level: advanced
---

# ww_signal_generator

`ww_signal_generator` drives outputs, as a member of the [IO trait family](io_family.md). It plays digital patterns on many pins at a steady rate, and analog waveforms on DACs. The crate is `no_std` by default. It depends on `wire_weaver`, `ww_si` (`Hertz`, `Second`, `Volt`), `ww_logic_analyzer` and `ww_adc`. It reuses the encodings and `Edge` of `ww_logic_analyzer`, and `SampleFormat` and `Linear` of `ww_adc` for DAC tables.

Add it to the dependencies of an [[API crate]]:

```toml
[dependencies]
ww_signal_generator = "0.1"
```

It is the reverse of [`ww_logic_analyzer`](ww_logic_analyzer.md): that crate samples many digital channels on one clock, and this one drives them. A square wave from a timer pin is [`ww_pwm`](ww_pwm.md), not this crate. `WaveformGenerator` is for real DACs: the DAC of an MCU with a DMA table, a DDS chip, or a lab function generator.

## Traits

A device with a pattern generator, such as DMA to GPIO or a PIO program, implements `PatternGenerator`. A device with analog outputs implements `WaveformGenerator`. A device can have both, neither, or only one.

### `PatternGenerator`

`PatternGenerator` drives digital channels from a pattern at a steady rate, all switching on the same tick:

```rust
#[ww_trait]
pub trait PatternGenerator {
    #[effect(read)]
    fn capabilities() -> PgCapabilities<'i>;
    #[effect(edit)]
    fn configure(config: PgConfig<'i>) -> Result<PgActual, PgError>;
    #[credit]
    #[effect(edit)]
    sink!(pattern: StreamChunk<'i>);
    #[effect(actuate)]
    fn start() -> Result<(), PgError>;
    #[effect(actuate)]
    fn stop();
    #[effect(read)]
    fn status() -> PgStatus;
}
```

* `capabilities` - the channels, the rates, the pattern memory, which encodings it accepts (`raw` / `transitions`), and which conditions can start the output (`external_start`, `analyzer_start`).
* `configure` - sets the channels, the rate, the repetition (`Repeat::Once`, `Times(n)` or `Forever`), the idle levels and the condition that starts the output (`Start`, below). It returns what it actually set, and drops a pattern already loaded.
* `pattern` - the pattern data, appended in order. `Open` starts a new pattern, and `Close` marks it complete. The credit of this [[sink]] is the device's free pattern memory, so a host can never overrun it.
* `start` - starts the output now, or arms it to wait for `PgConfig::start`. Started before the pattern is complete, it plays what it has while the sink keeps filling. It stops with `PgStatus::Underrun` when the host falls behind.
* `stop` - stops the output, and the channels go to their idle levels.
* `status` - `Idle`, `Loading { samples }`, `Ready`, `Running { repeat, t_start }`, `Done { t_start }` or `Underrun`.

**Replaying a capture.** The `pattern` sink takes `ww_logic_analyzer::StreamChunk`: `Raw` words or `Transitions` per channel. That is the item type that `LogicAnalyzer::read_raw`, `read_transitions` and `LogicStream` produce. To replay a capture, a host reads it out in an encoding that the generator accepts (`PgCapabilities::raw` or `::transitions`). It feeds the chunks to the sink unchanged, and carries the capture's rate and channel mapping over into `PgConfig`.

A **start condition** (`Start`) says when the output starts. `Now` starts on `start()`. `External { edge }` starts on the external trigger input. `AnalyzerTrigger` starts when this device's own `LogicAnalyzer` triggers, so a stimulus and its response share one time base. `PgCapabilities::external_start` and `analyzer_start` say which ones work.

**Pins.** While a pattern plays, its channels belong to the generator. `ww_gpio::Pin::set_mode` and `set_output_level` on the same pin answer `PgError::InUse`, while reading the level still works.

### `WaveformGenerator`

`WaveformGenerator` drives DAC outputs, with one [[sub-trait]] per channel:

```rust
#[ww_trait]
pub trait WaveformGenerator {
    ww_impl!(channel[]: WaveformChannel);
    #[effect(read)]
    fn capabilities() -> WgCapabilities<'i>;
    #[effect(actuate)]
    fn start_together(channels: MaxLen<RefVec<'i, u8>, MAX_CHANNELS>) -> Result<(), WgError>;
}

#[ww_trait]
pub trait WaveformChannel {
    #[effect(actuate)]
    fn set(waveform: Waveform) -> Result<WaveformActual, WgError>;
    #[effect(actuate)]
    fn stop(level: Volt) -> Result<Volt, WgError>;
    #[effect(read)]
    fn state() -> WaveformState;
    #[credit]
    #[effect(edit)]
    sink!(table: MaxLen<RefVec<'i, u8>, MAX_TABLE_CHUNK>);
}
```

* `capabilities` - the channels with their ranges, rates, resolution and table formats (`WgChannelInfo`).
* `start_together` - starts every channel in the list that is already `set`, on the same tick of the sample clock, so their phases line up. It answers `WgError::Unsupported` when the channels don't share a clock.
* `WaveformChannel::set` - starts or changes the waveform of one output. It returns what the DAC actually does: the clamped levels, and the frequency that its sample clock divides to.
* `stop` - stops and holds a level, returning the level actually held.
* `state` - `Stopped { level }`, `Held { waveform }` (set, waiting for `start_together`), or `Running { waveform, actual }`.
* `table` - the raw DAC codes of a `Shape::Arbitrary` waveform, appended in order, with `Open` and `Close` around one table. The credit of this [[sink]] is the channel's free table memory.

A waveform is `Waveform { shape, freq, amplitude, offset, phase }`. The amplitude is peak-to-peak, and the phase is against the other channels in `start_together`. The shapes are:

* `Sine`, `Square { duty }`, `Triangle` and `Sawtooth { rising }`.
* `Dc`, the offset alone.
* `Arbitrary { format, once }`, the codes of the `table` sink. They play once per period, or once and then hold with `once`. Fed faster than it plays, a `once` table is a streamed DAC output.

Table codes are raw. `WgChannelInfo::code_to_volt` converts them to volts: a `Linear`, the same pair that `ww_adc` uses the other way round.

## Types

* `PgCapabilities<'i>` - `channels: MaxLen<RefVec<'i, PgChannelInfo<'i>>, MAX_CHANNELS>`, `rates: MaxLen<RefVec<'i, RateLimit>, MAX_RATE_LIMITS>`, `memory: u32`, `raw` / `transitions: bool`, `external_start` / `analyzer_start: bool`.
* `PgChannelInfo<'i>` - `name`, `gpio_pin: Option<u8>` (the same pin's index in the device's `ww_gpio::Bank`).
* `PgConfig<'i>` - `channels: MaxLen<RefVec<'i, u8>, MAX_CHANNELS>`, `rate: Hertz`, `repeat: Repeat`, `idle: u32` (bit `i` is the idle level of `channels[i]`), `start: Start`.
* `Repeat` - `Once`, `Times(u32)`, `Forever`.
* `Start` - `Now`, `External { edge: Edge }`, `AnalyzerTrigger`.
* `PgActual` - `rate: Hertz`, `width: u8` (the raw word width that the generator expects).
* `PgStatus` - `Idle`, `Loading { samples: u32 }`, `Ready`, `Running { repeat: u32, t_start: Second }`, `Done { t_start: Second }`, `Underrun`; `sized`, with a `unib32` [[discriminant]].
* `PgError` - its own `NoSuchChannel`, beside the [common errors](../api/errors.md#common-errors). It is unsized and [[evolvable]], with a `unib32` discriminant, and `PatternGenerator` uses it.
* `WgCapabilities<'i>` - `channels: MaxLen<RefVec<'i, WgChannelInfo<'i>>, MAX_CHANNELS>`.
* `WgChannelInfo<'i>` - `name`, `min` / `max: Volt`, `max_freq: Hertz`, `max_sample_rate: Hertz`, `bits: u8`, `table_len: u32`, `code_to_volt: Linear`, `formats: MaxLen<RefVec<'i, SampleFormat>, MAX_FORMATS>`.
* `Waveform` - `shape: Shape`, `freq: Hertz`, `amplitude: Volt`, `offset: Volt`, `phase: u16` (`0..=65535` = `0..360°`).
* `Shape` - `Sine`, `Square { duty: u16 }` (`0..=65535` = `0..100%`), `Triangle`, `Sawtooth { rising: bool }`, `Dc`, `Arbitrary { format: SampleFormat, once: bool }`.
* `WaveformActual` - `freq: Hertz`, `amplitude: Volt`, `offset: Volt`.
* `WaveformState` - `Stopped { level: Volt }`, `Held { waveform: Waveform }`, `Running { waveform: Waveform, actual: WaveformActual }`; `sized`, with a `unib32` discriminant.
* `WgError` - its own `NoSuchChannel`, beside the [common errors](../api/errors.md#common-errors). It is unsized and evolvable, with a `unib32` discriminant, and `WaveformGenerator` and `WaveformChannel` share it.

Every enum and struct derives `#[derive_shrink_wrap]` with `owned(feature = "std")` and `cfg_attr_borrowed(feature = "defmt", derive(defmt::Format))`. The crate's `std` feature therefore turns on the [[owned]] `*Owned` variants, and its `defmt` feature turns on `defmt::Format`.

## Composing into a device API

```rust
#[ww_api_root]
pub trait MyBench {
    ww_impl!(la: ww_logic_analyzer::LogicAnalyzer);
    ww_impl!(pattern: ww_signal_generator::PatternGenerator);
    ww_impl!(dac: ww_signal_generator::WaveformGenerator);
}
```

A device with both `ww_logic_analyzer` and `PatternGenerator` can replay what it just captured. A host reads the capture out in an encoding that both share, and feeds it straight to the `pattern` [[sink]]. See [`ww_logic_analyzer`](ww_logic_analyzer.md#composing-into-a-device-api).
