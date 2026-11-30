---
level: advanced
---

# ww_pwm

`ww_pwm` is the PWM pair of the [IO trait family](io_family.md). One trait sets the frequency, duty cycle and polarity of PWM outputs. The other measures pulses on devices with a capture timer: frequency, duty cycle, pulse width or edge count. The crate is `no_std` by default. It depends only on `wire_weaver` and `ww_si` (for the quantities `Hertz` and `Second`).

Add it to the dependencies of an [[API crate]]:

```toml
[dependencies]
ww_pwm = "0.1"
```

## Traits

| Trait        | What it is for                                                       | Who implements it          |
|--------------|-----------------------------------------------------------------------|-----------------------------|
| `Pwm`        | `channel[]` of PWM outputs: frequency, duty, polarity.                 | Every device with PWM       |
| `PwmCapture` | `channel[]` of inputs measuring frequency, duty, pulse width, edges.   | Devices with timer capture  |

Measuring pulses is a trait of its own, not a mode of the channels of `Pwm`. It needs a timer in capture mode, and most devices with PWM outputs don't have one spare on every channel. A plain PWM driver therefore implements `Pwm` only.

### `Pwm`

```rust
#[ww_trait]
pub trait Pwm {
    ww_impl!(channel[]: PwmChannel);

    #[effect(read)]
    fn capabilities() -> PwmCapabilities<'i>;
}

#[ww_trait]
pub trait PwmChannel {
    #[effect(actuate)]
    fn set_output(output: PwmOutput) -> Result<PwmActual, PwmError>;
    #[effect(actuate)]
    fn set_duty(duty: Duty16) -> Result<Duty16, PwmError>;
    #[effect(actuate)]
    fn stop(idle_high: bool) -> Result<(), PwmError>;
    #[effect(read)]
    fn state() -> PwmState;
}
```

* `channel[]` - one PWM output per channel; channel `n` is `channels[n]` of `capabilities()`.
* `capabilities()` - the channels (name, group, whether a channel also captures), and the range of frequency and duty; see `PwmCapabilities` under [Types](#types).
* `set_output` - starts or changes a channel's output: frequency, duty, polarity, and edge-aligned or center-aligned counting. It returns what it actually set, the nearest that the hardware can do. Channels that share a timer ([`PwmChannelInfo::group`](#types)) share its frequency. Setting a different frequency on another channel of the same group fails with `PwmError::SharedTimer`.
* `set_duty` - changes only the duty, keeping the frequency, and returns the duty it set. It fails with `CommonError::WrongState` while the channel is idle.
* `stop` - stops the output, leaving the pin high or low.
* `state` - the channel's current output, or `PwmState::Idle`.

### `PwmCapture`

```rust
#[ww_trait]
pub trait PwmCapture {
    ww_impl!(channel[]: PwmCaptureChannel);
}

#[ww_trait]
pub trait PwmCaptureChannel {
    #[stream(CaptureValue, counted)]
    fn capture(config: CaptureConfig) -> Result<CaptureConfig, PwmError>;

    #[effect(edit)]
    fn set_capture(config: CaptureConfig) -> Result<CaptureConfig, PwmError>;
    #[effect(read)]
    fn read_capture() -> Result<CaptureSample, PwmError>;
}
```

* `channel[]` - one capture input per channel. Channel `n` has the same index as in the `channel[]` of `Pwm`; see `PwmChannelInfo::capture`.
* `capture` - a counted [stream function](../api/streams.md#stream-functions). The host opens it with what to measure (`CaptureMode`) and the measurement window (`CaptureConfig::gate`), and gets back what the device set. Then it receives one `CaptureValue` per window until it closes the [[stream]]. The [[stream unit]] is a measurement. The [[stream head]] of each [[event]] carries the end of the window as its time, and how many measurements the device dropped ([stream delivery](../nomicon/stream_loss.md)).
* `set_capture` - picks what to measure and the window without a stream, for polling with `read_capture`. It returns what it actually set.
* `read_capture` - the last measurement, without waiting on the stream. It fails with `CommonError::WrongState` before the first measurement completes.

## Types

* `PwmOutput` - what to set: `freq: Hertz`, `duty: Duty16`, `inverted: bool`, `phase_correct: bool`. `Duty16` is the alias of `exact_units` that maps 0..=65535 to 0..100 %. `phase_correct` selects center-aligned counting instead of edge-aligned counting.
* `PwmActual` - what the device actually set: `freq: Hertz`, `duty: Duty16`.
* `PwmState` - `Idle` or `Output(PwmActual)`, with a `unib32` [[discriminant]].
* `PwmCapabilities<'i>` - `channels: MaxLen<RefVec<'i, PwmChannelInfo<'i>>, MAX_CHANNELS>`, `min_freq` / `max_freq: Hertz`, `duty_bits: Fixed<Bit, One, u8>`. `duty_bits` is the duty resolution of the hardware. It keeps its name because the `Duty16` fields already read as "duty".
* `PwmChannelInfo<'i>` - `name: MaxLen<&'i str, MAX_NAME_LEN>`, `group: TimerGroup`, `capture: bool`. `TimerGroup` is a newtype of `u8`, equal for channels that share a timer. `capture` says that the channel is also reachable through `PwmCapture`, at the same index.
* `CaptureConfig` - `mode: CaptureMode`, `gate: Second`. The gate is the measurement window, or for `PulseWidth` how long the device waits for a pulse to start.
* `CaptureMode` - `Off`, `Frequency`, `DutyCycle`, `PulseWidth`, `EdgeCount`; `sized`, with a `unib32` discriminant.
* `CaptureSample` - `t: Second` (the end of the window), `value: CaptureValue`.
* `CaptureValue` - `Frequency(Hertz)`, `DutyCycle(Duty16)`, `PulseWidth(Second)`, `EdgeCount(u32)`, with a `unib32` discriminant. The variant always matches `CaptureConfig::mode`.
* `PwmError` - its own `SharedTimer`, beside the [common errors](../api/errors.md#common-errors). It is unsized and [[evolvable]], with a `unib32` discriminant. Each [[method]] lists the variants it returns (`#[errors]`).

Every enum and struct derives `#[derive_shrink_wrap]` with `owned(feature = "std")` and `cfg_attr_borrowed(feature = "defmt", derive(defmt::Format))`. The crate's `std` feature therefore turns on the [[owned]] `*Owned` variants, and its `defmt` feature turns on `defmt::Format`. `Hertz` and `Second` don't derive `PartialEq`, because their `NumericValue` can carry an `f32`. Compare their `prefix` and `value` fields directly where needed.

## Composing into a device API

A device puts its PWM outputs and, when it can measure, its capture inputs on its API root as separate [[resources]], as the crate `tests/io_pwm_api` does:

```rust
#[ww_api_root]
pub trait IoPwmTest {
    ww_impl!(pwm: ww_pwm::Pwm);
    ww_impl!(pwm_capture: ww_pwm::PwmCapture);
}
```

`Pwm` and `PwmCapture` each contain their own `channel[]`, so the resources end up two levels deep: `pwm.channel(0).set_output(..)`, `pwm_capture.channel(0).set_capture(..)`.

## Mock server (`tests/io_pwm`)

`tests/io_pwm` is a small PWM device in memory for end-to-end tests. Instead of driving real hardware, it tracks each channel's actual output in a `Model` that the test shares. It also keeps the last configured mode and measurement of each capture channel.

The mock shows the [[handler]] names that `ww_codegen!` expects for a trait nested in an array, such as `pwm_channel_set_output` and `pwm_capture_channel_read_capture`. It also shows how the [[server]] sends a measurement on a channel's counted `capture` [[stream]] from the device's [[event]] loop. The server keeps a `ww_stream::tx::Counted` state per channel for that (`stream_pwm_capture_channel_capture`):

```rust
api_impl::stream_data_ser()
    .pwm_capture()
    .channel(idx)
    .capture_send_blocking(&mut self.capture[idx as usize], &value, 1, Some(t), out)?;
```

`tests/io_pwm/src/lib.rs` holds the full mock server and the [[client]] calls of the test:

* `capabilities`;
* `set_output`, `set_duty`, `stop` and `state`;
* `set_capture` and `read_capture`;
* the `capture` stream opened with its configuration, an invalid configuration refused, and the stream closed.
