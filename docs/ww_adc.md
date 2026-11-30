---
level: advanced
---

# ww_adc

`ww_adc` is the analog input of the [IO trait family](io_family.md). It offers three ways to read an ADC:

* a single calibrated reading;
* continuous sampling, streamed to the host;
* a lossless block capture into device RAM after a trigger.

The crate is `no_std` by default. It depends only on `wire_weaver`, `ww_numeric` and `ww_si` (for `Volt`, `Hertz`, `Second` and `NumericValue`).

Add it to the dependencies of an [[API crate]]:

```toml
[dependencies]
ww_adc = "0.1"
```

## Traits

A thermometer or a battery monitor implements `Adc` only, and a data logger adds `AdcStream`. A device that samples faster than its link carries adds `AdcCapture`, for example 500 kS/s over USB full speed. A trait that a device leaves out of its API tree costs it nothing.

### `Adc`

`Adc` lists the channels with their units and ranges, and takes one calibrated reading on demand:

```rust
#[ww_trait]
pub trait Adc {
    #[effect(read)]
    fn read(channel: u8) -> Result<Reading, AdcError>;
    #[effect(read)]
    fn capabilities() -> AdcCapabilities<'i>;
}
```

* `read` - one calibrated reading of `channel`, in the channel's unit. It answers `NoSuchChannel`, `CommonError::Busy` when a [[stream]] or a capture can't be interrupted, `CommonError::NoPower` or `CommonError::Timeout`.
* `capabilities` - the channels, their units, ranges and calibration; see `AdcCapabilities` under [Types](#types) below.

Channels are numbered `0..n` in the order that `AdcCapabilities::channels` lists them, and every other [[method]] addresses a channel by that index. The device takes several `Adc::read` calls one after the other, even in one multi-call. To read several channels at the same instant, capture one **sample set**: one sample of every configured channel. That is `AdcCapture::capture` with `sets: 1` and `Trigger::Now`, and it needs `CaptureCapabilities::simultaneous` to say that the hardware supports it.

### `AdcStream`

`AdcStream` samples the chosen channels continuously, and sends the samples while the link keeps up:

```rust
#[ww_trait]
pub trait AdcStream {
    #[stream(SampleBlock<'i>, counted)]
    fn samples(config: StreamConfig<'i>) -> Result<StreamActual, AdcError>;
    #[effect(read)]
    fn stream_capabilities() -> StreamCapabilities<'i>;
}
```

* `samples` - a counted [stream function](../api/streams.md#stream-functions). The host opens it with the channels, rate and format to sample. It gets back what the device set, the nearest rate the hardware can do, or an `AdcError`. Each `SampleBlock` holds whole sample sets, interleaved in the order of `StreamConfig::channels` and packed as `StreamConfig::format`.
* `stream_capabilities` - the rates, channel counts and formats that the [[stream]] supports.

Closing the stream stops sampling, and the device still sends the blocks it already sampled. Opening the stream again restarts it with the new configuration. Only one stream runs at a time.

The [[stream unit]] is a sample set. The framework adds a [[stream head]] to each [[event]] ([stream delivery](../nomicon/stream_loss.md)). The head holds the position, the sets the device dropped, and the device time of a block's first set. A block therefore holds only sample data:

```rust
// host
let (actual, mut samples) = adc.adc_stream().samples(config).call().await??;
while let Ok(ev) = samples.recv_event().await {
    match ev {
        StreamEvent::Item { pos, units, t, value, .. } => { /* `units` sets from set `pos`, the first at `t` */ }
        StreamEvent::Gap { at, units, cause, .. } => { /* `units` sets missing from `at` */ }
        _ => {}
    }
}

// device, in the event loop: two sets just sampled, the first at `t`
api_impl::stream_data_ser().adc_stream().samples_send_blocking(&mut server.samples, &block, 2, Some(t), &mut server.sink())?;
```

### `AdcCapture`

`AdcCapture` is the lossless capture. Samples go into device RAM at any rate that the hardware can do, and the host reads them out afterwards:

```rust
#[ww_trait]
pub trait AdcCapture {
    #[effect(read)]
    fn capture_capabilities() -> CaptureCapabilities<'i>;
    #[effect(job)]
    fn capture(config: CaptureConfig<'i>) -> Result<CaptureActual, AdcError>;
    #[effect(read)]
    fn capture_status() -> CaptureStatus;
    #[effect(read)]
    fn capture_read(offset: u32, len: u16) -> Result<MaxLen<RefVec<'i, u8>, MAX_CAPTURE_READ_LEN>, AdcError>;
    #[effect(edit)]
    fn capture_abort();
}
```

* `capture_capabilities` - the rates, the memory depth, which triggers work, and the formats.
* `capture` - arms a capture, replacing a previous capture and its data. With `Trigger::Now` it starts at once. Otherwise it samples `pre_trigger` sets continuously, waits for the trigger, then takes the rest.
* `capture_status` - where the capture stands: `Idle`, `Armed`, `Triggered { t }`, or `Done { t_first, t_trigger, sets }` once the data is ready. A host polls it until `Done`.
* `capture_read` - reads `len` bytes of the captured data from `offset`. The data is raw samples, interleaved in the order of `CaptureConfig::channels` and `CaptureActual::bytes` long. The first `pre_trigger` sets come before the trigger. It answers `CommonError::WrongState` before a capture is done, and `CommonError::InvalidArgument` outside the data.
* `capture_abort` - stops an armed or running capture and drops its data.

## Types

* `Reading` - `value: NumericValue` (in the channel's unit and prefix), `raw: u32` (the converter's raw code, for checking the calibration), `t: Second`.
* `AdcCapabilities<'i>` - `channels: MaxLen<RefVec<'i, ChannelInfo<'i>>, MAX_CHANNELS>`.
* `ChannelInfo<'i>` - `name`, `unit: SIExpr<'i>`, `prefix: Prefix`, `min` / `max: NumericValue`, `bits` (the converter's resolution), `calibrated: bool`, `raw_to_value: Option<Linear>`. The unit is one of `ww_si` or the device's own, in full or by reference to one that the API lists; see [run-time units](runtime_units.md). `raw_to_value` says how raw samples of a [[stream]] or a capture turn into values, and is `None` when they don't do so linearly.
* `Linear` - `scale: f32`, `offset: f32`; `value = raw * scale + offset`.
* `SampleFormat` - `U8`, `U16`, `Packed12` (two 12-bit samples in three bytes), `I16`, `I24`; `sized`, with a `unib32` [[discriminant]].
* `StreamCapabilities<'i>` - `max_total_rate: Hertz` (all channels together), `max_channels: u8`, `formats: MaxLen<RefVec<'i, SampleFormat>, MAX_FORMATS>`.
* `StreamConfig<'i>` - `channels: MaxLen<RefVec<'i, u8>, MAX_CHANNELS>` (the interleave order), `rate: Hertz`, `format: SampleFormat`, `flush_interval: Option<Second>`. The device sends a partial block at least once per `flush_interval`. `None` lets the device choose, around 10 ms.
* `StreamActual` - `rate: Hertz`, what opening `samples` actually set.
* `SampleBlock<'i>` - `data: MaxLen<RefVec<'i, u8>, MAX_BLOCK_LEN>`, the raw bytes of the stream.
* `CaptureCapabilities<'i>` - `max_total_rate: Hertz`, `max_bytes: u32`, `simultaneous: bool` (the channels of one sample set are taken at the same instant), `level_trigger` / `external_trigger: bool`, `formats: MaxLen<RefVec<'i, SampleFormat>, MAX_FORMATS>`.
* `CaptureConfig<'i>` - `channels`, `rate: Hertz`, `sets: u32` (the total, `pre_trigger` included), `pre_trigger: u32`, `trigger: Trigger`, `format: SampleFormat`.
* `Trigger` - `Now`, `Rising { channel, level: NumericValue }`, `Falling { channel, level }`, `External`; `sized`, with a `unib32` discriminant.
* `CaptureActual` - `rate: Hertz`, `bytes: u32` (the size of the data once done).
* `CaptureStatus` - `Idle`, `Armed`, `Triggered { t: Second }`, `Done { t_first: Second, t_trigger: Option<Second>, sets: u32 }`; `sized`, with a `unib32` discriminant.
* `AdcError` - its own `NoSuchChannel`, beside the [common errors](../api/errors.md#common-errors). It is unsized and [[evolvable]], with a `unib32` discriminant, and every trait in the crate shares it.

Every enum and struct derives `#[derive_shrink_wrap]` with `owned(feature = "std")` and `cfg_attr_borrowed(feature = "defmt", derive(defmt::Format))`. The crate's `std` feature therefore turns on the [[owned]] `*Owned` variants (`ChannelInfoOwned`, `AdcCapabilitiesOwned`, `StreamConfigOwned`, `CaptureConfigOwned`, ...), and its `defmt` feature turns on `defmt::Format`. Both sides use the types without a lifetime as they are: `Reading`, `Hertz`, `Second`, `StreamActual`, `CaptureActual`, `CaptureStatus`, `AdcError` and so on.

## Composing into a device API

A device puts the traits it supports on its API root, or nests them under a group, as `tests/io_adc_api` does:

```rust
#[ww_api_root]
pub trait IoAdcTest {
    ww_impl!(adc: ww_adc::Adc);
    ww_impl!(adc_stream: ww_adc::AdcStream);
    ww_impl!(adc_capture: ww_adc::AdcCapture);
}
```

## Worked example (`tests/io_adc`)

`tests/io_adc` runs a mock [[server]] that implements all three traits. `tests_common::start_device` runs it on an in-process `ww_device::Server`, against a generated [[client]] and the real host [[event]] loop. `tests/credit_sink` is another worked example of the pattern. The tests are a convenient reference for wiring the traits up on the server side:

* `capabilities_and_read` - queries `Adc::capabilities` and reads a calibrated and an uncalibrated channel. It checks `AdcError::NoSuchChannel` for an index out of range.
* `stream_open_receive_close` - opens `AdcStream::samples` with an unsupported format, which answers `AdcError::Unsupported` and opens nothing. Then it opens the [[stream]] with a good configuration, where the mock caps the rate at 500 kHz as real hardware would. It receives a block with its position, set count and time, and closes the stream. `Adc::read` answers `AdcError::Busy` while the stream runs.
* `capture_now_trigger_and_read` - `AdcCapture::capture` with `Trigger::Now` completes at once (`CaptureStatus::Done`). `capture_read` returns the data and checks the range it reads, with `CommonError::InvalidArgument` past the end. `capture_abort` drops the data, and `CommonError::WrongState` follows.
* `capture_polled_trigger_progresses_to_done` - a trigger other than `Now` (`Trigger::Rising`) arms the capture. The mock advances `Armed` -> `Triggered` -> `Done` by one state per `capture_status` poll. This stands in for the real wait on the trigger, and the host polls as it would poll a real device.
