---
level: nomicon
---

# Inside ww_dfu: the simulated device

The [scenario pages](ww_dfu.md#the-scenarios) show real exchanges. They come from a test crate, `tests/dfu_scenarios`, that runs a host and a device with firmware logic on a simulated flash. This page says what the simulation is, so you can tell what a transcript proves and what it leaves out.

The next pages read a transcript ([Reading a transcript](ww_dfu_transcripts.md)) and show the real records `ww_dfu` carries ([The other side: chunky](ww_dfu_chunky.md)).

## Simulated flash

The device's flash has two banks with NOR semantics. Programming only clears bits, so writing over data that is not erased corrupts it, as on a chip:

```rust
--8<-- "tests/dfu_scenarios/src/flash.rs:nor_program"
```

| Part | Size in the simulation |
|---|---|
| a slot | 8 chunks of 64 bytes, 512 bytes |
| an erase block | 128 bytes, two chunks |
| plan area | as large as the scenario needs, none for A/B |
| apply journal | a bit per step, cleared without an erase |
| live record | what an updater remembers of its session |

The bootloader logic runs first at every reset, as on a device, and applies a stored plan or switches the slot.

## One core, one clock

The device runs as a task next to the host on one single-threaded runtime, as firmware runs on one core. Every run of a scenario interleaves host and device the same way. Over the simulated links the clock is paused too, so timeouts never depend on the load of the machine.

A reset restarts the device task on the same link endpoint, running the bootloader logic first. The host reconnects as it would to a real device.

The firmwares are generated `ww_dfu` [[servers]]: `tests/dfu_app_api`, `tests/dfu_lean_app_api` and `tests/dfu_updater_api`.

## Power cuts

A test injects a cut at a given step, half way into it:

```rust
--8<-- "tests/dfu_scenarios/src/flash.rs:cut"
```

`Apply(n)` cuts the bootloader while it applies the stored plan. `Download(n)` cuts an updater while it applies a step it just received. The scenario then boots again and checks that the session resumes from its journal or record and that the image is right at the end.

## The links

The links are the real ones from `ww_device` up, and simulated below that by `wire_weaver_client::in_process`:

| Link | What is real | What is not |
|---|---|---|
| USB, 64 or 512 B packets | the USB framing on both ends | enumeration, data toggles, NAKs |
| UDP | the UDP framing and `ww_device::udp` | the kernel |
| WebSocket | the `ws` client and `ww_device::ws` over an in-memory pipe | TCP |

With nothing in a kernel, every scenario runs on tokio's paused clock. The packing of messages into packets and [[datagrams]] and the order of both ends' frames are then the same on every run.

Two tests run a scenario over real sockets on localhost and check its outcome only: `parcel_freight_1s_app_bulk_over_udp_sockets` and `pit_stop_freight_1l_upd_bulk_over_tcp`. RTT is not used: with a [[debug probe]] attached a device is flashed directly, without a bootloader.

Changing a scenario's link is one line:

```rust
--8<-- "tests/dfu_scenarios/src/scenarios.rs:link_line"
```
