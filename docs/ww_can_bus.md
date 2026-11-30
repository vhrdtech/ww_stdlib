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
#[ww_api_root]
trait Bridge {
    ww_impl!(can[]: ww_can_bus::Can);
}
```

Every item beyond the six required ones is optional; a simple node leaves them all out:

```rust
ww_codegen!(
    my_api::Bridge for Server,
    server = true,
    omit = [
        "can.set_mode", "can.recover", "can.tx_abort", "can.tx_events", "can.bus_errors",
        "can.protocol_status", "can.bus_load", "can.detect_timing", "can.filters", "can.set_layout",
        "can.rx_buffers", "can.tx_buffers", "can.transceiver", "can.terminator", "can.test_pins"
    ],
);
```

## Sending and receiving

```rust
let mut rx = node.can().rx().call().await?;
let mut tx = node.can().tx().await?;
tx.send_owned(TxFrameOwned { frame, marker: Some(TxMarker(UNib32(1))) }).await?;
while let Ok(event) = rx.recv_event().await {
    if let StreamEvent::Item { t, value, .. } = event {
        println!("{t:?} {:?} {:02x?}", value.frame.id, value.frame.data);
    }
}
```

`rx` is a [[counted stream]]. The [[stream head]] of every [[event]] carries the frame's position and the time it
was received. It also carries the number of frames the device lost right before it, to a full receive FIFO or a full
link buffer.

`tx` is a [[credit sink]] in bytes of serialized frames. The controller drops a frame it can't send as configured,
such as an FD frame while FD is off. In a mode that doesn't send, it drops every frame. `tx_events` reports it as
`TxOutcome::Rejected`.

## Configuration

```rust
pub struct CanConfig {
    pub mode: Mode,                       // Off, Config, Normal, Restricted, ListenOnly, Internal/ExternalLoopback, Test, Sleep
    pub nominal: Timing,                  // arbitration phase
    pub fd: Option<FdConfig>,             // data phase timing, TDC, ISO / non-ISO; None: classic only
    pub options: Options,                 // one_shot, presume_ack, triple_sample, tx_pause, tx_order, rx_overflow,
                                          // edge_filtering, protocol_exception, wake_on_bus
    pub bus_off_recovery: Option<Second>, // recover by itself after this long; None: wait for `recover`
}

pub enum Timing {
    Rate { rate: Baud, sample_point: Share }, // sample point in ‰ of the bit, 0-1000
    Segments(BitTiming),                      // prescaler (clock periods per quantum), seg1, seg2, sjw in time quanta
}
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
let actual = node
    .can()
    .configure(CanConfig {
        mode: Mode::Normal,
        nominal: Timing::Rate { rate: Baud::kilo(500u16), sample_point: Share::try_new(875)? },
        fd: Some(FdConfig {
            data: Timing::Rate { rate: Baud::mega(2u8), sample_point: Share::try_new(750)? },
            tdc: Tdc::Auto,
            iso: true,
        }),
        options,
        bus_off_recovery: Some(Second::milli(100u8)),
    })
    .call()
    .await?;
let nominal = actual.nominal.segments().unwrap(); // e.g. prescaler 1, seg1 139, seg2 20 at 80 MHz
```

## Frames

```rust
pub struct Frame<'i> {
    pub id: CanId,                                  // Standard(U11) or Extended(U29)
    pub kind: FrameKind,                            // Data, Remote { len }, Fd { brs, esi }, DataLongDlc { dlc }
    pub data: MaxLen<RefVec<'i, u8>, MAX_DATA_LEN>, // up to 64 bytes
}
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
sends it to [[observers]] when the state changes:

```rust
let mut status = node.can().observe_status().await?;
while let Ok(s) = status.recv().await {
    if s.state == ErrorState::BusOff { node.can().recover().call().await?; }
}
```

[[Methods]] return `CanError`: the [common errors](../api/errors.md#common-errors) (unsupported, invalid argument,
in use, wrong state, ...) and three of its own:

* `OutOfFilters { max }`: fall back to fewer or wider filters;
* `OutOfMemory { available }`: use a smaller layout or schedule;
* `BusOff`: recover first.

Each method lists what it
returns with `#[errors(..)]`. Errors on the bus are not errors of a call: they are counted in `Status` and reported
one by one on `bus_errors`.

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

## More

The [ww_can_bus reference](ww_can_bus_reference.md) has every item of `Can` and which controllers have what.
It also covers controller groups (`CanGroup`), CAN XL, the debugger items and what the device measures. Sleep and the
transceiver, filters and message memory, and time-triggered CAN are there too.
