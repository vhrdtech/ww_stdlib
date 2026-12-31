---
level: basic
---

# ww_can_bus

Part of the [IO trait family](io_family.md). `ww_can_bus` is the WireWeaver API of CAN controllers: a USB-CAN
adapter, a gateway, a node with a CAN port, a bus analyzer or debugger. The host configures the bus, sends and
receives classic, CAN FD and CAN XL frames, and watches the controllers' error state. It is `no_std` by default and
depends on `wire_weaver` and `ww_si` (`Baud` bit rates, `Hertz` clocks, `Ohm` terminators, `Second` timestamps).

```toml
[dependencies]
ww_can_bus = "0.1"                                    # classic and FD
ww_can_bus = { version = "0.1", features = ["xl"] }   # plus CAN XL
```

## Traits

| Trait | What it is | Who implements it |
|---|---|---|
| `Can` | One controller with its transceiver: configure, receive, send, error state; optional items for everything only some controllers have | Every device |
| `CanGroup` | Controllers that share clock, power and message RAM (all FDCAN instances of an STM32): `interface[]` of `Can`, enable / disable, clock source and frequency, group-wide performance | Devices that mirror such hardware |
| `CanTimeTriggered` | Time-triggered CAN (ISO 11898-4) of one controller | Controllers with TTCAN (FDCAN1 of an STM32H7) |
| `CanXl` | CAN XL frames of one controller (`xl` feature) | Controllers with CAN XL |

A simple bridge puts its controllers straight into its API and implements the six required items of `Can`
(`capabilities`, `configure`, `config`, `status`, `rx` and `tx`):

```rust
--8<-- "tests/book_api/src/lib.rs:can_bridge"
```

Every item beyond the six required ones is optional; a simple node leaves them all out:

```rust
--8<-- "tests/book/src/can_bridge.rs:bridge_codegen"
```

## Sending and receiving

```rust
--8<-- "tests/io_can/src/lib.rs:send_receive"
```

`rx` is a [[counted stream]]. The [[stream head]] of every [[event]] carries the frame's position and the time it
was received. It also carries the number of frames the device lost right before it, to a full receive FIFO or a full
link buffer.

`tx` is a [[credit sink]] in bytes of serialized frames. The controller drops a frame it can't send as configured,
such as an FD frame while FD is off. In a mode that doesn't send, it drops every frame. `tx_events` reports it as
`TxOutcome::Rejected`.

## Configuration

```rust
--8<-- "ww_can_bus/src/config.rs:can_config"

--8<-- "ww_can_bus/src/config.rs:timing"
```

A host asks for a bit rate and sample point, or for exact segments. `configure` always answers with segments, so the
host sees what the controller runs at. `BitTiming` counts like SocketCAN and the M_CAN `NBTP` register. A bit is
`1 + seg1 + seg2` quanta of `prescaler` clock periods, sampled after `1 + seg1`. `BitTiming::bit_rate(clock)` and
`BitTiming::sample_point()` therefore follow from the answer and `Capabilities::clock`.

The numbers are typed through `ww_si`, and each takes the same bytes as its plain number:

* segments are `Fixed<units::TimeQuantum, One, _>`;
* the prescaler is a `Prescaler`, in clock cycles per time quantum;
* TDC offsets and the measured delay are `Fixed<units::Cycle, One, u8>`, in clock periods;
* a sample point or a bus load is a `Share`, in ‰ and bounded to 0-1000.

`Capabilities::nominal` / `data` give the segment limits, as SocketCAN's `can_bittiming_const` does, for a host that
computes timings itself.

`Tdc::Auto` leaves the transceiver delay compensation to the device (offset at the data sample point), and the answer
says the offset it set. A setting the controller doesn't have is `CommonError::Unsupported`, a bit rate it can't reach
`CommonError::InvalidArgument`. `configure` takes the controller off the bus and back as its hardware needs (frames
queued for sending stay queued) and ends in `CanConfig::mode`.

```rust
--8<-- "tests/io_can/src/lib.rs:configure"
```

## Frames

```rust
--8<-- "ww_can_bus/src/frame.rs:frame"
```

`CanId::standard(0x123)` and `CanId::extended(0x18FF_0001)` build an ID (`None` when out of range).
`FrameKind::DataLongDlc` is a classic frame with 8 bytes and a DLC of 9-15 on the wire, for bus debuggers.

A received frame is an `RxFrame { frame, filter }`, `filter` being the `FilterIndex` of the filter element that
accepted it (`None` without filters or for non-matching frames). A frame to send is a `TxFrame { frame, marker }`.
Its `TxMarker` comes back in the frame's `TxEvent`, so a host matches TX events to what it sent. The marker maps to
M_CAN's message marker, MCP2518FD's sequence number and gs_usb's echo ID. On the wire a classic standard frame with 8 bytes takes 12 bytes as an
`RxFrame` or `TxFrame`, a 64-byte FD frame with a marker 69.

A device with CAN XL carries those frames on a trait of its own, see [CAN XL](ww_can_bus_reference.md#can-xl).

## Time

Received frames, TX events and bus errors carry their time in the [[stream head]] of their [[event]]. The time is a
`Second` of the device's one clock (`ww_timebase::Clock`), in the [[prefix]] and number type the device picks. That
is usually a `u32` of µs, which wraps every 71.6 minutes, and the host unwraps it around `Clock::now()`.

`Capabilities::timestamps` says how fine the time is and where in the frame the device took it:

* at the start of frame: M_CAN, bxCAN in TTCM, MCP2518FD;
* at the end of frame: gs_usb;
* by software, when the frame was read out: controllers without hardware timestamps.

On a device without a clock, `Capabilities::timestamps` is `None` and the heads carry no time.

## Status and errors

`status` is an observable read-only [property](../api/properties.md): `Status { state, tec, rec, last_error,
last_data_error }`, `state` being `Stopped`, `Active`, `Warning`, `Passive`, `BusOff` or `Sleeping`. The device
sends it to [[observers]] when the state changes. `bus_load` and `transceiver_state` are observable the same way:

```rust
--8<-- "tests/io_can/src/lib.rs:status"
```

A device that serves `Can` keeps an `ObserveState` and hands it out with `observe_state()`. It calls
`mark_changed_..()` for each property it changes by itself, and `poll_properties` from its event loop: without that
call an observer gets nothing ([the device's side of observing](../advanced/observe_device.md)). The mock server of
`tests/io_can` does this:

```rust
--8<-- "tests/io_can/src/lib.rs:observe_device"
```

A device that doesn't send these changes names the properties in its `ww_codegen!` call, such as
`not_observed = ["can.status"]`, and then needs no `ObserveState`. It refuses to have them observed, as a device older
than wire version `w3.2` does, and a host reads them instead.

[[Methods]] return `CanError`: the [common errors](../api/errors.md#common-errors) (unsupported, invalid argument,
in use, wrong state, ...) and three of its own:

* `OutOfFilters { max }`: fall back to fewer or wider filters;
* `OutOfMemory { available }`: use a smaller layout or schedule;
* `BusOff`: recover first.

Each method lists what it
returns with `#[errors(..)]`. Errors on the bus are not errors of a call: they are counted in `Status` and reported
one by one on `bus_errors`.

## A gateway without its program

A gateway may have to stop sending when the program behind it crashes. The controller has the optional trait `arming`
for this ([Arming a level](../advanced/arming.md)). An API turns it on where it mounts `Can`, by saying how long the
device waits and what its driver does then:

```rust
--8<-- "tests/io_can_api/src/lib.rs:gateway"
```

A program calls `arm` on the controller and pings it. When the pings stop, the device closes the streams of the
controller and runs the driver's steps, which here take the controller off the bus. No value of `Can` is safe on every
bus, so the API crate declares none. Without `steps`, the controller stays on the bus and sends what is queued.

With `hold = required`, the device refuses `set_termination` and `test_pins` until a program has armed the controller.
It does not refuse `configure` and `tx`, because they do not drive an output of the device itself.

A bridge that mounts `Can` without such a declaration has no `arming`, and its firmware does not change. A device that
already declares a `hold` for a controller and serves it with the table `Holds` leaves the trait out with
`omit = ["can.arming"]`.

## A CAN interface for the host

`ww_can_bridge` makes a device that serves `ww_can_bus::Can` a CAN interface of the host. A host program then reaches
the nodes behind it by WireWeaver's CAN link (`ClientConfig::can`), and `ww` does too, because `ww_std_cli` registers
the bus name. The name has the form `ww_can[:SERIAL][#CHANNEL]@BITRATE[/DATA_BITRATE]`: `ww_can@500k` opens the only
USB device that serves `ww_can_bus`, and `ww_can:0035003A#1@1M/5M` opens channel 1 of the device with that serial for
CAN FD. In place of the serial, the device's user label works too: `ww_can:left@500k`. A serial number goes before a
label of the same text, and a label that several devices have opens none of them.
A channel is an index into the device's array of `Can`. A device with a single `Can` has channel 0 only.

`ww list --can` lists these devices with the names to type, and opens none of them. Which device serves `ww_can_bus`
comes from the API it reports over USB. A device whose API this machine has not seen is listed as such: `ww introspect`
reads it once, and the device is known from then on.

When the bus opens, the bridge does the following:

1. It reads the channel's configuration, to restore it later.
2. It configures the channel in normal mode at the bit rates of the name. The sample point is 87.5 % up to 500 kbit/s,
   80 % up to 800 kbit/s and 75 % above. `BridgeConfig` sets other sample points.
3. It sets filters that accept extended frames only, since WireWeaver's CAN link uses 29-bit identifiers. A device
   without `filters` passes every frame, and the link ignores the others.
4. It opens `rx` and `tx`.

Frames the device lost (the gaps of `rx`) count as receive overflows of the interface. A switch of the whole bus to new
bit rates (`BusDiscovery::switch_bit_rate`) configures the channel again, and once more to go back when a node refuses.
`CanBus::close` returns once the bridge has restored the configuration it read and, if it set filters, filters that
accept every frame. `ww` and the hub close their buses before they end. A bus dropped without a close starts the same
restore in a task of the runtime, which a program that ends right after never finishes. When the device goes away, the
bus closes with an error.

## Tests

`tests/io_can` runs two mock nodes end to end through the real host event loop. A minimal node leaves every optional
item out. A full node has every optional item, and the test covers:

* internal loopback through the filters;
* TX events with markers and queue times;
* bus-off and recovery;
* explicit modes and configuration steps;
* raw protocol status, timing detection and bus load;
* sleep and wake-up, the transceiver, buffers, the terminator and test pins.

`tests/io_can_group` runs a group of two controllers: clock selection, enable / disable and independent interfaces.
It also covers time-triggered operation and CAN XL frames.

`tests/can_bridge` runs `ww_can_bridge` against a simulated board with two channels, one on a simulated bus of
`ww_can_sim`. A host reads a node's ids through it. The test also checks the configuration, the filters, lost frames,
a bit-rate switch and a refused one, the restore on close and an unplugged board.

## More

The [ww_can_bus reference](ww_can_bus_reference.md) has every item of `Can` and which controllers have what.
It also covers controller groups (`CanGroup`), CAN XL, the debugger items and what the device measures. Sleep and the
transceiver, filters and message memory, and time-triggered CAN are there too.
