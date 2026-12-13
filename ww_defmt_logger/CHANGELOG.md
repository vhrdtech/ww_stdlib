# ww_defmt_logger changelog

## Unreleased

## [0.8.0] - 2026-12-13

### Breaking

- `FRAME_OVERHEAD` is a `Bytes<u8>` (was `usize`): take the number with `.get()`.
- `DefmtLogger::pending_bytes() -> usize` is `pending() -> Bytes<u32>`.

### Fixes

- A failed frame serialization in the pump panics through a plain `panic!` instead of `expect`. `expect` linked the
  error's `Debug` (`core::fmt`) into the firmware. Behaviour is the same. `rp2` `usb_log` has 100 bytes of `.text`
  less, together with `ww_stream`'s same fix.

- The RTT tee never blocks (STD-26, first hardware user Donguru API-10):
  - A probe set the channel to blocking on attach (`probe-rs` does). A burst of logging then stalled the firmware
    inside the logger's critical section until it read.
  - A full channel with no reader would stall it for good.
  - Each frame now goes to the channel in one write with the mode forced to `NoBlockSkip`.
  - A frame is whole or skipped and counted (`rtt_skipped()`), so the host never decodes half a frame either.
  - 512 bytes more RAM with the `rtt` feature.

### Features

- Turns on `ww_stream`'s new `streams` feature, which holds the reliable streams it sends logs on (SRV-60).
- First version (STD-26): the `defmt` global logger of a WireWeaver device.
  - `global_logger!(NAME, SIZE)` makes a `DefmtLogger<N>` the `#[defmt::global_logger]`.
  - Frames go into a lock-free ring (critical section on the producer side only, whole frames committed at once).
  - Frames are teed to an `rtt-target` up channel with the `rtt` feature (`set_rtt_channel`).
  - `pump(&mut Reliable<S>)` moves whole frames from the event loop into the `ww_log::LogDefmt::frames` stream's store,
    up to 512 bytes per item, `units` = frames.
  - Frames the ring dropped go into the stream's `lost` in their place.
  - `encoding()` for `LogDefmt::DEFMT`, `dropped_frames()`, `pending_bytes()`.
