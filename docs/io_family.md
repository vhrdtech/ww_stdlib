---
level: basic
---

# IO trait family

The IO trait family is a set of global WireWeaver trait crates for devices that expose IO over the wire. Such
devices include dev boards bridging their pins to a host, USB adapters (FTDI-like dongles, Bus Pirate-like probes),
motor controllers, sensor nodes and lab instruments. A device picks the traits it implements and puts each one once into
its API tree (`ww_impl!`). Nothing here assumes a particular kind of device.

## Crates

| Crate | Traits | What it's for |
|---|---|---|
| [`ww_gpio`](ww_gpio.md) | `Bank`, `Pin` | Logical-pin GPIO: read, drive, reconfigure, watch edges |
| [`ww_uart`](ww_uart.md) | `Uart` | Bridge a serial port; watch both lines of a link without driving them (optional) |
| [`ww_can_bus`](ww_can_bus.md) | `Can`, `CanGroup`, `CanTimeTriggered`, `CanXl` | CAN / CAN FD controllers: frames, error state, optional filters, TX events, bus errors, buffers, debugger items; groups sharing a clock; TTCAN; CAN XL |
| [`ww_i2c`](ww_i2c.md) | `I2c`, `I2cWatch`, `I2cMonitor` | Master transfers and bus recovery; autonomous polling; bus sniffing |
| [`ww_spi`](ww_spi.md) | `Spi` | Master transfers with CS held across operations; bus sniffing (optional) |
| [`ww_adc`](ww_adc.md) | `Adc`, `AdcStream`, `AdcCapture` | One calibrated reading; continuous streaming; triggered block capture |
| [`ww_pwm`](ww_pwm.md) | `Pwm`, `PwmCapture` | PWM channel outputs; pulse/frequency measurement on capture-capable channels |
| [`ww_onewire`](ww_onewire.md) | `OneWire` | Reset, ROM search, addressed transactions, strong pull-up |
| [`ww_timebase`](ww_timebase.md) | `Clock` | Device time, clock sync (master/slave), time-of-day for a master |
| [`ww_logic_analyzer`](ww_logic_analyzer.md) | `LogicAnalyzer`, `LogicStream` | Timestamped capture of many digital channels, triggered or streamed |
| [`ww_signal_generator`](ww_signal_generator.md) | `PatternGenerator`, `WaveformGenerator` | Digital pattern playback (replays a capture); DAC waveforms |

[`ww_si`](ww_si.md) and [`ww_numeric`](ww_numeric.md) underpin all of them: every physical value on the wire is a
typed `ww_si` quantity, not a raw integer with an implied unit.

What only some devices have is never a [[method]] that answers "not supported" on most implementers. A function with
state, configuration and several items of its own is its own trait. So `AdcStream` and `AdcCapture` are separate from
`Adc`, `I2cMonitor` and `I2cWatch` from `I2c`, and `PwmCapture` from `Pwm`. A thermometer implements `Adc` only, and a
data logger adds `AdcStream`. An I2C sniffer may implement only `I2cMonitor`, with no master at all.

A function that is one [[stream]] is an [optional item](../api/optional_items.md) of the main trait instead
(`Uart::monitor`, `Spi::monitor`). An [[array]] of ports (`ww_impl!(uart[]: Uart)`) then carries it without a second
array or trait to keep in sync. A device without the hardware leaves it out (`omit = ["uart.monitor"]`). A host finds
out what a device has through [[introspection]]: [[global trait paths]] and left-out items. Within a
trait, it asks the `capabilities()` method.

## Shared conventions

The traits of the family follow the same conventions, so host code written for one of them reads the others.

### Capabilities, queried at run time

Every core trait has a [[method]] shaped like `capabilities()`. It describes ranges, rates, formats and which optional
behaviors work, so a host does not have to special-case devices by name:

| Crate | Capability methods |
|---|---|
| `ww_gpio` | `Bank::capabilities`, `Pin::capabilities` |
| `ww_i2c` | `I2c::i2c_capabilities` |
| `ww_spi` | `Spi::capabilities` |
| `ww_adc` | `Adc::capabilities`, `AdcStream::stream_capabilities`, `AdcCapture::capture_capabilities` |
| `ww_pwm` | `Pwm::capabilities` |
| `ww_onewire` | `OneWire::capabilities` |
| `ww_timebase` | `Clock::info` |
| `ww_logic_analyzer` | `LogicAnalyzer::capabilities`, `LogicStream::stream_capabilities` |
| `ww_signal_generator` | `PatternGenerator::capabilities`, `WaveformGenerator::capabilities` |

### One configuration call per bus

A host configures a bus or bank in one call with one struct, not a [[property]] per setting. The calls are
`Uart::configure(UartConfig)`, `I2c::i2c_configure(I2cConfig)`, `Spi::configure(SpiConfig)`,
`Can::configure(CanConfig)`, `Bank::configure(BankConfig)` and `OneWire::configure(OneWireConfig)`. Each answers with
the same struct as the device set it. It shows the baud rate or clock that the divider settled on, and the IO level in
force. A host thus sees the rounding, and a port never runs with half a configuration.

[[Stream]] functions that configure what they watch do the same (`Uart::monitor` answers its `MonitorConfig`).

### The IO level in the configuration

On adapters with level translators, the IO level is a field of that configuration: `io_level: Option<Volt>`. `None`
leaves it as it is, and a device without level control answers `None`. The capabilities list the levels it can take in
the same fields everywhere: `io_levels` for discrete levels, and `io_level_min` and `io_level_max` for an adjustable
supply.

PWM, ADC, logic analyzer and signal generator channels sit on pins of a GPIO bank or bus and use its level. The logic
analyzer sets its own input threshold per capture.

### Common errors beside each crate's own

Each crate has its own error enum: `ww_gpio::GpioError`, `ww_uart::UartError`, `ww_i2c::I2cError`,
`ww_spi::SpiError`, `ww_can_bus::CanError`, `ww_adc::AdcError`, `ww_pwm::PwmError` and `ww_onewire::OneWireError`.
The analyzer and generators have `ww_logic_analyzer::LaError` and `ww_signal_generator::PgError` or `WgError`. Beside it, every item returns
[`ww_error::CommonError`](../api/errors.md#common-errors) for the [[common errors]] that every device shares:

- `Unsupported`: this device does not have the mode, level or feature asked for;
- `InvalidArgument`;
- `InUse`: the pins or peripheral already serve another function;
- `Busy` and `WrongState`;
- `NoPower`: the level translators or output buffers have no supply;
- `Refused`: a safety rule of the device declines the [[request]];
- `Timeout`.

Only what a caller acts on specifically stays crate-specific: `Nack` and `Arbitration` for I2C, `NoPresence` for
1-Wire, `NoSuchChannel`, `SharedTimer`. Host code handles the common part of any of them the same way (`e.common()`).
Each [[method]] lists the variants it can return with `#[errors(..)]`.

### Typed details of common errors

The common errors `InUse`, `InvalidArgument`, `WrongState`, `NoPower`, and `Refused` carry a detail that tells the host
why. A standard crate cannot know the holders and rules of your board. The detail is therefore a type that your device
names once, at the root of its API. The traits keep their signatures: `ww_gpio::Bank` is the same trait on every
device, and the device refuses a pin with its own detail.

Name the type with `detail` on the API root. It is an enum with one doc line per variant, and the line is the text
a host prints.

```rust
--8<-- "tests/gpio_detail_api/src/lib.rs:root"
```

A handler returns `wire_weaver::Error<'_, GpioError, PinDetail>`, or `CommonError<'_, PinDetail>` for an item without an error
type. The detail is `Detail::Typed(..)` for a variant of your enum. `Detail::text(..)` is for library code that has no
detail type, such as the helpers in `ww_counters` and `ww_bus_slave`, which accept any detail type.

```rust
--8<-- "tests/gpio_detail/src/lib.rs:claim"
```

The device sends the variant as a few bytes and no text, which saves flash on small microcontrollers. The generated client decodes the
detail with `typed::<PinDetail>()`, and prints the variant's doc line when it shows the error.

```rust
--8<-- "tests/gpio_detail/src/lib.rs:client"
```

The host helpers `ww_gpio_hl`, `ww_i2c_hl`, and `ww_pin_probe` keep the reply as the device sent it (`CommonReply`), so
a typed detail reaches the caller unchanged.

### Typed values through `ww_si`

Voltages, frequencies, baud rates and durations are `ww_si` quantities (`Volt`, `Hertz`, `Baud`, `Second`), never a
bare integer with an implied unit. The device reports in whatever storage and prefix suit it, such as a `u32` of µs or
an `f32` of volts. The host reads any of them.

Timestamps, in [[method]] results and in [[stream heads]] alike, are `ww_si::Second`. They count the time since the
device's own clock started, in the prefix and number type that the device picks. A fixed-width value wraps: a `u32` of
µs wraps after about 71.6 minutes. A host that needs the full value reads `Clock::now()` and unwraps around it. Devices
whose traits carry timestamps (a logic analyzer, an ADC capture, an I2C monitor) share one clock, so their timestamps
line up.

### Arrays of channels

A bank, bus or generator with several identical [[resources]] exposes them as `ww_impl!(name[]: Trait)`, a WireWeaver
[[array]] of [[sub-traits]]. Examples are `ww_gpio::Bank::pin`, `ww_pwm::Pwm::channel` and
`ww_signal_generator::WaveformGenerator::channel`. Every other [[method]] that addresses one of them takes a plain index
into that same array. The order is the one in which the `*Info` or `*Capabilities` type of the crate lists them. No
bitmasks and no names go on the wire.

### Monitors

Watching a bus without taking part in it is a [[counted stream]] function. `Uart::monitor` and `Spi::monitor` are
optional items of the bus trait. `I2cMonitor::records` is a trait of its own, because I2C monitoring also exists without
a master (`I2cMode::MonitorOnly`) and next to the master's own traffic. A monitor reports one record per transaction or
frame. A master that also wants to see its own traffic sets the matching monitor flag where the trait offers one, such
as `I2cMode::Master { monitor: true, .. }`.

On CAN, monitoring is a mode of the controller (`ww_can_bus::Mode::ListenOnly`) on its one `rx` [[stream]], not a
separate item.

### Streams opened with their configuration

A [[stream]] that needs a configuration is a [stream function](../api/streams.md#stream-functions). The family has
`AdcStream::samples`, `LogicStream::data`, `Pin::event`, `PwmCaptureChannel::capture`, `Spi::monitor`,
`I2cMonitor::records` and `Uart::monitor`. The host opens one with the configuration as its arguments, and gets back
what the device set, or an error. Closing the stream stops sampling or monitoring. Opening it again starts a new session
with the new configuration, so there is no separate configure, start and stop to keep in sync.

```rust
--8<-- "tests/io_adc/src/lib.rs:open"
```

### Positions, losses and time in counted streams

Every [[stream]] of the family that carries measured or received data to the host is a [[counted stream]]
([stream delivery](../nomicon/stream_loss.md)). Each [[event]] carries three things in its [[head|stream head]]:

- its position in the unit of the stream: a sample set, a byte, a frame or an edge, as the rustdoc of the stream says;
- how many units the device dropped right before it;
- the device time of its first unit.

Item types carry no positions or losses, and only the time that is their own. An `RxChunk` is bytes and line flags,
with the arrival time of its last byte if the device measures it. An `I2cRecord` or `SpiFrame` carries when the
transaction ended, and a `SampleBlock` holds raw samples. A host sees exactly what it missed and where
(`StreamEvent::Gap`). It also sees whether the device dropped it (no host, a full buffer) or the link lost it.

### Credit sinks for bulk data to the device

Sometimes the host sends more than fits one reply: a UART's `tx` bytes, a `PatternGenerator`'s pattern, a
`WaveformChannel`'s arbitrary table. There the item is a [[credit sink]] (`#[credit] sink!(..)`) rather than a plain
[[sink]]. The free buffer of the device is the credit, so the host can never overrun it. `Open` and `Close` mark where
one logical write begins and ends.

## Composing a device API

A device picks whichever traits it supports and puts each one into its API tree once, outside any trait [[array]].
Generic tools then find it by [[global trait path]]:

```rust
--8<-- "tests/book_api/src/lib.rs:family_bridge"
```

Channels of different crates that happen to be the same physical pin name each other by `gpio_pin: Option<u8>`, an
index into that device's `ww_gpio::Bank::pin`. Examples are `ww_logic_analyzer::ChannelInfo::gpio_pin` and
`ww_signal_generator::PgChannelInfo::gpio_pin`. A tool can then show "logic analyzer channel 3 = `PA5` = GPIO pin 5"
without guessing from names.

Each crate's own page, linked in the table above, has its traits, types and a worked example.
