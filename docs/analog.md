---
level: advanced
---

# Analog in and out

Most devices have a few analog pins, and the [[standard library]] gives them three kinds of traits. `ww_adc` reads voltages through an ADC. `ww_pwm` produces a PWM signal, which a filter or a motor driver turns into an average voltage or a power level. `ww_signal_generator` plays patterns and waveforms. This chapter shows an ADC reading, a capture that is faster than the link, and a PWM output, and says where the third trait fits.

The examples come from the tests of the crates `io_adc` and `io_pwm`. A [[simulated device]] serves the traits, and a generated [[client]] calls them. Run the tests from a checkout of the `ww_stdlib` repository:

```sh
cargo nextest run -p io_adc -p io_pwm
```

## Reading one voltage

A thermometer or a battery monitor serves the trait `Adc`. It has two calls: `capabilities` lists the channels, and `read` returns one calibrated reading of a channel. The channels are numbered from 0 in the order of the list, and every other call uses the same numbers.

Each channel of the list has a name, a unit, a range and the number of bits of the converter. A flag says whether the reading is calibrated. The unit is known only at run time, because it depends on the device. The [[client]] gets it back as a `ww_si` unit. A tool can therefore print "mV" or "K" without a table of its own.

The test asks for the channels, reads the first one and reads a channel that does not exist:

```rust
--8<-- "tests/io_adc/src/lib.rs:read"
```

The simulated input reads 2048 of 4095 counts at a 3.3 V reference, which is 1650 mV. A channel that does not exist is refused with the error `NoSuchChannel` of the trait.

## Sampling faster than the link

A converter can run at hundreds of kilohertz, which is more than a USB full-speed link carries. Two more traits cover this, and a device serves the ones that it needs:

| Trait        | What it does                                                                  | Loses samples         |
|--------------|-------------------------------------------------------------------------------|-----------------------|
| `AdcStream`  | sends blocks of samples while the link keeps up                               | counted, never silent |
| `AdcCapture` | samples into device memory at full speed, and the host reads them afterwards  | never                 |

`AdcStream` is a [counted stream](../api/streams.md#stream-functions). A host opens the [[stream]] with the channels, the rate and the sample format, and gets back what the device set. Each block holds whole **sample sets**, which are one sample of every configured channel, interleaved. The [[stream head]] of each block's [[event]] says how many sets the device dropped and where.

<figure class="vz-figure" markdown="0">
--8<-- "docs/figures/adc_stream_blocks.svg"
<figcaption>Two blocks of a stream with two channels. The head of block 2 says that it starts at set 5 and that 2 sets were lost before it.</figcaption>
</figure>

`AdcCapture` takes the same calls as a [logic analyzer capture](logic_capture.md#taking-a-capture). You arm it with a configuration, poll the status until it is `Done`, read the bytes, and abort or arm again. With `Trigger::Now` it takes one set of several channels at the same instant, when `simultaneous` in the capabilities is true. The test takes four samples of one channel and reads them back:

```rust
--8<-- "tests/io_adc/src/lib.rs:capture"
```

The device returns the bytes in the order of the configured channels, with the samples before the trigger first. A read outside the data is refused with `InvalidArgument`, and a read after `capture_abort` with `WrongState`.

## Producing a PWM signal

The trait `Pwm` has one `channel[]` [[array]] of outputs. Channel `n` is the entry `n` of the capabilities, which also tell the frequency range and the number of duty bits. A channel sets three things: the frequency, the duty cycle and the polarity.

The duty cycle is a `Duty16`, a fraction of the period in 16 bits, so `32768` is 50 %. The device sets the nearest value its timer can do and returns what it set. Channels that share a timer share its frequency. Setting another frequency on a second channel of the group fails with `PwmError::SharedTimer`.

The test starts a 10 kHz output at 50 %, changes only the duty, and stops the channel:

```rust
--8<-- "tests/io_pwm/src/lib.rs:output"
```

`stop` takes the level that the pin keeps afterwards. `set_duty` on a channel that does not run is refused with `WrongState`.

Measuring a pulse is a separate trait, `PwmCapture`, because it needs a timer in capture mode that a plain PWM driver does not have. It reports the frequency, the duty cycle, the pulse width or the number of edges of an input.

## Playing patterns and waveforms

The trait `PatternGenerator` of `ww_signal_generator` plays digital patterns on several pins. It takes the same chunks that a [logic analyzer](logic_capture.md) produces, so a host can replay a capture on another device. The trait `WaveformGenerator` drives a DAC with a waveform or a table that you send on a [credit sink](../nomicon/sink_credit.md). The [reference page](ww_signal_generator.md) lists both.

## Where to go next

- [Block devices and SD cards](block_and_sd.md) is the next chapter.
- [`ww_adc`](ww_adc.md), [`ww_pwm`](ww_pwm.md) and [`ww_signal_generator`](ww_signal_generator.md) list every type and error.
