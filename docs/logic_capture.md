---
level: advanced
---

# A logic analyzer capture

A logic analyzer records the levels of several digital signals against one clock. You then see which signal changed first and how long each level lasted. The trait `LogicAnalyzer` of the crate `ww_logic_analyzer` puts such a capture behind a WireWeaver API. The device samples into its own memory, and the host reads the result when the capture is done. This chapter takes one capture from configuration to waveform.

The examples come from the tests of the crate `logic_analyzer`. A simulated analyzer samples a made-up signal on three pins, so every capture has known contents. Run the tests from a checkout of the `ww_stdlib` repository:

```sh
cargo nextest run -p logic_analyzer
```

## Why the device keeps the samples

Sampling several channels at megahertz rates produces more data than most links carry. A capture into device memory loses nothing at any rate. The device samples at its own speed, and the host reads the data afterwards at the speed of the link. A device that can also send samples while it records offers the trait `LogicStream`, which the [reference page](ww_logic_analyzer.md#logicstream) describes.

A device puts the trait into its API like any other trait:

```rust
--8<-- "tests/logic_analyzer_api/src/lib.rs:api"
```

## Asking what the analyzer can do

The call `capabilities` lists what the device has:

- the channels;
- the highest sample rate for a number of channels;
- the size of the capture memory;
- which encodings a read can return;
- which triggers work.

Ask first, so that your configuration only uses what the device has. The simulated analyzer has three channels called `CLK`, `DATA` and `BUSY`. Each channel names the GPIO pin that it samples, so a tool can show which analyzer channel is which pin of the device.

## Taking a capture

A capture takes four calls:

1. Call `capture` with a `CaptureConfig`: the channels to sample, the rate, the number of samples, how many of them come before the trigger, and the trigger itself. The device returns a `CaptureActual` with the rate and the number of samples that it set. The memory may hold fewer samples than you asked for.
2. Poll `status` until it says `Done`. The states are `Idle`, `Armed`, `Triggered` and `Done`.
3. Read the samples with `read_raw`, or the edges of one channel with `read_transitions`.
4. Call `capture` again with a new configuration, or `rearm` to repeat the last one. Both replace the data of the previous capture.

With `Trigger::Now` the capture starts at once. The test takes such a capture and reads all 64 samples back:

```rust
--8<-- "tests/logic_analyzer/src/lib.rs:capture_now"
```

On the device, the [[handler]] of `capture` checks the configuration, takes the samples and sets the status:

```rust
--8<-- "tests/logic_analyzer/src/lib.rs:capture"
```

## Reading the samples

`read_raw` returns the samples of a range as raw words. Each sample is one word of `RawLayout::width` bits, and bit `i` of the word is the level of the `i`-th channel of your configuration. A reply holds at most `MAX_READ_LEN` bytes, so a long capture takes several reads. The chunk says how many samples it holds:

```rust
--8<-- "tests/logic_analyzer/src/lib.rs:read_raw"
```

The time of sample `k` is `t_first + k / rate`, where `t_first` comes from the status and the rate is the one that the device set. The timestamps use the [device time](../advanced/device_time.md) of the device.

## Reading only the edges

A signal that rarely changes costs a lot as raw words and almost nothing as edges. `read_transitions` returns the edges of one channel: its level at the start of the range, and the sample indices where it toggles. The reply holds at most `MAX_EDGES` edges. When the device stopped for that reason, `scanned_to` says where the next call starts.

```rust
--8<-- "tests/logic_analyzer/src/lib.rs:read_transitions"
```

The test asks for the clock channel and draws the whole capture as a waveform. A `#` is a high level and an `_` a low one:

```rust
--8<-- "tests/logic_analyzer/src/lib.rs:edges"
```

```text
--8<-- "docs/generated/logic_analyzer/capture.txt"
```

The clock toggles every 4 samples. `DATA` rises at sample 20 and stays high.

## Starting on a trigger

A capture of interest usually starts at a trigger condition, such as a rising edge on a chip-select line. You also want to see what happened just before it. A `Trigger::Stages` list names the condition, and `pre_trigger` says how many samples before it the device keeps. The device samples continuously, discards the oldest samples while it waits, and keeps the last `pre_trigger` ones when the condition is met.

<figure class="vz-figure" markdown="0">
--8<-- "docs/figures/logic_pre_trigger.svg"
<figcaption>A capture with 8 samples before the trigger. Older samples are gone; sample 0 of the capture is the first kept one.</figcaption>
</figure>

The test triggers on a rising edge of `DATA` and keeps 8 samples before it. The status then says where the trigger fell:

```rust
--8<-- "tests/logic_analyzer/src/lib.rs:trigger"
```

A stage can combine level and edge conditions on several channels. Some devices also match a decoded UART byte, an I2C address or the first byte of an SPI transfer. `TriggerCapabilities` lists what the device supports. A condition it does not support is refused with `Unsupported`.

## What goes wrong

The simulated analyzer refuses a read before any capture with `WrongState`, and a channel it does not have with `NoSuchChannel`. The first is a [[common error]] and the second belongs to the trait:

```rust
--8<-- "tests/logic_analyzer/src/lib.rs:errors"
```

## Where to go next

- [Analog in and out](analog.md) is the next chapter.
- [`ww_logic_analyzer`](ww_logic_analyzer.md) lists every type, the encodings and the triggers.
- [`ww_signal_generator`](ww_signal_generator.md) replays a capture on another device.
