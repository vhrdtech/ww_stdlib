---
level: advanced
---

# ww_can_bus reference

This page covers what [`ww_can_bus`](ww_can_bus.md) offers beyond the common case:

* every item of `Can`;
* controller groups;
* CAN XL;
* the items for bus debuggers, filters and message memory;
* time-triggered CAN.

## `Can`

```rust
#[ww_trait]
pub trait Can {
    #[effect(read)]
    fn capabilities() -> Capabilities<'i>;
    #[effect(edit)]
    fn configure(config: CanConfig) -> Result<CanConfig, CanError>;
    #[effect(read)]
    fn config() -> CanConfig;
    property!(ro status: Status);
    #[counted]
    stream!(rx: RxFrame<'i>);
    #[credit]
    #[effect(outbound)]
    sink!(tx: TxFrame<'i>);

    #[optional] #[effect(edit)] fn set_mode(mode: Mode) -> Result<Mode, CanError>;
    #[optional] #[effect(edit)] fn recover() -> Result<(), CanError>;
    #[optional] #[effect(edit)] fn tx_abort() -> Fixed<units::Frame, One, u32>;
    #[optional] #[counted] stream!(tx_events: TxEvent);
    #[optional] #[counted] stream!(bus_errors: BusError);
    #[optional] #[effect(edit)] fn protocol_status() -> ProtocolStatus;
    #[optional] property!(ro bus_load: BusLoad);
    #[optional] #[effect(edit)] fn detect_timing(candidates: MaxLen<RefVec<'i, Timing>, 16>, per_candidate: Second)
        -> Result<Option<CanConfig>, CanError>;
    #[optional(filters)] #[effect(edit)] fn set_filters(filters: FilterConfig<'i>) -> Result<(), CanError>;
    #[optional] #[effect(edit)] fn set_layout(layout: MemoryLayout) -> Result<MemoryLayout, CanError>;
    #[optional(rx_buffers)] #[effect(edit)] fn rx_buffer(index: BufferIndex) -> Result<Option<BufferedFrame<'i>>, CanError>;
    #[optional(tx_buffers)] #[effect(outbound)] fn tx_buffer(index: BufferIndex, frame: Option<TxFrame<'i>>, period: Option<Second>)
        -> Result<(), CanError>;
    #[optional(transceiver)] #[effect(edit)] fn set_transceiver(mode: TransceiverMode) -> Result<TransceiverMode, CanError>;
    #[optional(transceiver)] property!(ro transceiver_state: TransceiverState);
    #[optional(terminator)] #[effect(actuate)] fn set_termination(termination: Termination) -> Result<Termination, CanError>;
    #[optional(terminator)] property!(ro termination: Termination);
    #[optional] #[effect(outbound, actuate)] fn test_pins(tx: TxPin) -> Result<BusLevel, CanError>;
}
```

| Item | Required | What it is for |
|---|---|---|
| `capabilities()` | yes | Controller clock, bit timing limits, FD and TDC, modes and options, FIFO / buffer / filter counts, memory, timestamps, transceiver modes, terminator values |
| `configure(CanConfig)` | yes | Mode, nominal and data bit timing, TDC, options and bus-off recovery in one call, answered with what was set |
| `config()` | yes | The configuration in effect, for a host attaching to a running node |
| `status` | yes | Error state, TEC / REC and the last protocol errors; observable, so a bus-off or a wake-up reaches the host without polling |
| `rx` | yes | Received frames, a counted stream (unit: frame) with the receive time in the head |
| `tx` | yes | Frames to send, a credit sink: the host never overruns the device's TX queue |
| `set_mode` | | Switch the mode alone, keeping timing, filters and layout (see [Debuggers](#debuggers)) |
| `recover()` | | Start the bus-off recovery on request |
| `tx_abort()` | | Drop every frame queued and not on the bus yet |
| `tx_events` | | When each sent frame went on the bus, with its marker and how long it waited, or why it didn't |
| `bus_errors` | | Every error detected on the bus: kind, phase, direction |
| `protocol_status()` | | The controller's raw protocol state |
| `bus_load` | | Bus load the device measures, sent once per window |
| `detect_timing` | | Find the bit timing of a running bus |
| `set_filters` (`filters`) | | Acceptance filters: exact ID, mask or range, into a FIFO (optionally high priority), a dedicated buffer, or rejected |
| `set_layout` | | Divide the message memory between filters, FIFOs, buffers and TX events |
| `rx_buffer` (`rx_buffers`) | | The latest frame of a dedicated RX buffer, without streaming every frame |
| `tx_buffer` (`tx_buffers`) | | A dedicated TX buffer: send once, or cyclically every `period` by the device |
| `set_transceiver`, `transceiver_state` (`transceiver`) | | Transceiver standby / silent / sleep, bus wiring faults |
| `set_termination`, `termination` (`terminator`) | | A switchable terminator (relay, MOSFET) |
| `test_pins` | | Production test: drive TX, read RX |

Which controllers have what:

| | bxCAN | M_CAN (STM32 FDCAN) | MCP2518FD | ESP32 TWAI | SocketCAN | gs_usb / candleLight |
|---|---|---|---|---|---|---|
| CAN FD | – | yes | yes | – | yes | yes |
| `tx_events` | – | TX event FIFO | TEF | – | own-message echo | echo frames |
| `bus_errors` | LEC | PEA / PED, LEC | diagnostics | error capture | error frames | BERR |
| `protocol_status` | ESR | PSR, ECR | TREC, BDIAG | status, error capture | state, berr-counter | GET_STATE |
| `set_filters` | filter banks | std / ext elements | 32 filters | one mask | socket filters | – |
| `set_layout` | – | message RAM (full M_CAN) | FIFO RAM | – | – | – |
| `rx_buffer` | – | dedicated RX buffers (full M_CAN) | FIFO of depth 1 | – | – | – |
| `tx_buffer` | mailboxes | dedicated TX buffers | FIFOs | – | BCM | – |
| `recover` | without ABOM | INIT | – | `initiate_recovery` | restart | reset |
| `Mode::Sleep` | sleep | clock stop | sleep | – | – | – |
| transceiver, terminator | board | board | board | board | `termination` | TERMINATION |
| `CanTimeTriggered` | TTCM (timestamps only) | TTCAN (FDCAN1 of an H7) | – | – | – | – |

## `CanGroup`

```rust
#[ww_trait]
pub trait CanGroup {
    ww_impl!(interface[]: Can);
    #[effect(read)]
    fn group_capabilities() -> GroupCapabilities<'i>;
    #[effect(edit)]
    fn enable() -> Result<GroupClock, CanError>;
    #[effect(edit)]
    fn disable() -> Result<(), CanError>;
    property!(ro group_state: GroupState);
    #[optional(clock)] #[effect(edit)] fn set_clock(clock: GroupClock) -> Result<GroupClock, CanError>;
    #[optional] #[effect(read)] fn performance() -> Performance;
}
```

On STM32 every FDCAN instance hangs off one kernel clock and one message RAM. No instance can be clocked, powered
down or laid out again alone, and `CanGroup` models that hardware.

The group starts disabled, with its clock off, in its lowest power state. `enable()` clocks it with the source and frequency set last, or with the device's default,
and answers the clock in effect. Then the host configures each `interface[i]` on its own. `disable()` needs every
controller in `Mode::Off`.

Advanced nodes pick the clock to hit an exact bit timing. While the group is disabled, they call
`set_clock(GroupClock { source, frequency })` with a source from `GroupCapabilities::clock_sources`, which lists the
name and frequency range of each. The answer is the nearest frequency that the dividers reach. The controllers then
report that clock in `Capabilities::clock` and count their time quanta in it.

A bridge leaves `set_clock` out and runs
on the default. A standalone controller with its own choice of oscillator, such as the MCP2518FD, is a group of one.

`performance()` is what the group guarantees together: the frames and bytes per second it passes on without loss. A
device whose controllers share a CPU or a link to the host knows this number, and the host can't.

A device that mirrors its hardware puts a group into its API instead of single controllers. The time-triggered and
XL parts go next to it as arrays indexed like the controllers, valid only at the indices that have the hardware:


```rust
#[ww_api_root]
trait Analyzer {
    ww_impl!(can: ww_can_bus::CanGroup);                 // can.interface[i]
    ww_impl!(can_tt[]: ww_can_bus::CanTimeTriggered);    // can_tt[i] is controller i
    ww_impl!(can_xl[]: ww_can_bus::CanXl);               // can_xl[i] is controller i
}
```

## CAN XL

CAN XL frames carry up to 2048 bytes, and a [[credit sink]] sizes the device's buffer for its largest item. The XL
frames are therefore not part of `Frame` but of `CanXl`, behind the cargo feature `xl`. Devices without XL then
neither reserve buffers of 2 KiB nor carry the types.

```rust
#[ww_trait]
pub trait CanXl {
    #[effect(edit)]
    fn configure_xl(config: Option<XlConfig>) -> Result<Option<XlConfig>, CanError>;
    #[counted] stream!(rx_xl: XlFrame<'i>);
    #[credit] #[effect(outbound)] sink!(tx_xl: XlTxFrame<'i>);
}
```

`XlFrame` has the 11-bit priority ID, the VCID, the SDU type, the SEC bit, the acceptance field and 1-2048 data
bytes. `XlConfig` sets the timing of the XL data phase, the TDC, and the PWM symbols that switch the transceiver mode
(CAN SIC XL). It also sets the error signalling of the data phase. It needs CAN FD configured on the controller. A
device that sends XL frames of full size takes WireWeaver messages of at least 2.1 KiB.

## Debuggers

`configure` sets a node up in one call. A bus debugger keeps every step in hand:

- `set_mode` switches the mode alone, keeping bit timing, filters and layout. `Mode::Config` stays off the bus, with
  TX recessive, while the host only configures. Then come `Restricted`, `ListenOnly`, a loopback, `Test`, `Sleep` or
  `Normal` again. Some items need configuration mode: `set_layout`, `set_filters` on most controllers, and
  `CanTimeTriggered::configure_tt`. They switch through it and back by themselves, and stay in it when called there.
- `protocol_status()` reads the controller's raw protocol state. It holds the activity (synchronizing, idle,
  receiving, transmitting), the error counters and the error logging counter. It also holds the last error codes of
  both phases and the flags of the last received FD frame. Protocol exceptions, the measured transceiver delay and
  the ECC errors of the message memory complete it. Reading it resets what the controller resets on a read.
- `bus_errors` reports every error with kind, phase and direction; `test_pins` drives TX and reads RX.
- Raw register access is not part of this crate: a device that offers it implements
  [`ww_memory`](ww_memory.md) next to it.

```rust
let can = dev.can().interface(0);
can.set_mode(Mode::Config).call().await?;
can.set_layout(MemoryLayout { standard_filters: Fixed::new(64), ..layout }).call().await?;
can.set_filters(filters).call().await?;
can.set_mode(Mode::ListenOnly).call().await?;
let ps = can.protocol_status().call().await?;
```

## Measured on the device

What the device sees better than the host is measured there:

- the times of receptions, TX events and bus errors, in the [[stream heads]] of the [[events]] (see
  [Time](ww_can_bus.md#time));
- `TxEvent::queued`: how long a frame waited from the moment the device accepted it to its start of frame, through
  queue, arbitration and retransmissions;
- `bus_load`: the busy time of the bus per window, the frames and the error frames, sent to [[observers]] once per
  window;
- `ProtocolStatus::tdc_value`: the transceiver loop delay the controller measured;
- `detect_timing(candidates, per_candidate)`: listens without acknowledging at each candidate timing. It answers
  the first timing at which a frame came in without errors, and leaves the controller configured with it in
  `ListenOnly`.

## Sleep and the transceiver

`Mode::Sleep` puts the controller to sleep. With `Options::wake_on_bus`, bus activity wakes it back into the mode
it was in, and `status` goes from `Sleeping` to `Active`. `set_transceiver` switches the transceiver separately, to
`Standby`, `Silent` or `Sleep`. Its `transceiver_state` [[property]] reports wiring faults as they appear: CAN_H or
CAN_L open or shorted, a dominant timeout, or over temperature.

## Filters, memory and dedicated buffers

```rust
node.can().set_filters(FilterConfigOwned {
    filters: MaxLen::new(vec![
        Filter { matching: FilterMatch::Exact(CanId::standard(0x100).unwrap()), action: FilterAction::Buffer(Index::new(2)) },
        Filter {
            matching: FilterMatch::Range { from: CanId::standard(0x200).unwrap(), to: CanId::standard(0x20F).unwrap() },
            action: FilterAction::Fifo { fifo: Index::new(0), high_priority: false },
        },
    ])?,
    non_matching_standard: NonMatching::Reject,
    non_matching_extended: NonMatching::Accept { fifo: Index::new(1) },
    reject_remote: false,
}).call().await?;
let latest = node.can().rx_buffer(Index::new(2)).call().await?; // the last 0x100 frame, if one came
```

The first matching filter wins. A device maps the list to its hardware (filter banks, elements, masks). When it
can't, it answers `OutOfFilters`, or `Unsupported` for a range on a controller with masks only.

Some controllers have a configurable message memory, `Capabilities::memory`, in 32-bit words
(`Fixed<units::Word, One, u32>`). On those, `set_layout` sets how many filters, FIFO elements, buffer elements and
TX events the memory holds, and how many data bytes an element takes. The controllers of a
group share the memory, so a layout that doesn't fit next to the others answers `OutOfMemory`.

`tx_buffer(index, Some(frame), Some(period))` makes the device send a frame cyclically, as a heartbeat. It keeps
sending until the host writes the buffer again or clears it with `None`.

## Time-triggered CAN

```rust
#[ww_trait]
pub trait CanTimeTriggered {
    #[effect(edit)]
    fn configure_tt(config: Option<TtConfig>) -> Result<Option<TtConfig>, CanError>;
    #[effect(edit)]
    fn set_schedule(triggers: MaxLen<RefVec<'i, Trigger>, MAX_TRIGGERS>) -> Result<(), CanError>;
    property!(ro tt_status: TtStatus);
}
```

`TtConfig` sets the level of ISO 11898-4, the role, the ID of the reference message, the length of the matrix cycle
and the network time unit. The role is slave, or potential time master with a priority. The controller must be in
`Mode::Config` or `Mode::Off`.

The schedule is a sorted list of triggers, and the trigger memory limits its length (`OutOfMemory`). Each trigger
holds a time mark, a cycle repeat and offset, and what to do:

* send the reference message;
* send a TX buffer, exclusively or in a merged arbitrating window;
* check a reception;
* watch;
* end the list.

`tt_status` reports the synchronization, the master role, the basic cycle and the error level (`TtErrorLevel`: none,
warning, error, severe).
