---
level: basic
---

# ww_log

`ww_log` is the log of a device. It carries either the device's `defmt` frames, which the host decodes with the firmware's ELF (`LogDefmt`), or text records for firmware without `defmt` (`LogText`). Both are [reliable streams](../nomicon/stream_loss.md): the device keeps what it logged until the host has it, also while no host is connected. It tells the host exactly how many messages it dropped and where.

The crate is `no_std` by default and depends only on `wire_weaver`.

```toml
[dependencies]
ww_log = "0.1"
```

```rust
--8<-- "tests/book_api/src/lib.rs:device"
```

The device side of `LogDefmt` is the crate `ww_defmt_logger`. It is the firmware's `defmt` global logger, and it also copies every frame to RTT (see [below](#the-device-side-ww_defmt_logger)).

## `LogDefmt`

```rust
--8<-- "ww_log/src/lib.rs:log_defmt"

--8<-- "ww_log/src/lib.rs:defmt_info"

--8<-- "ww_log/src/lib.rs:defmt_frames"
```

* `DEFMT` - the encoding that `defmt` is built with, which is its cargo feature `encoding-raw` or `encoding-rzcobs`. It also holds the [[build id]] of the firmware. The host takes the ELF with this build id to decode the frames, since the format strings are interned there and never sent.
* `frames` - the log. **Its unit is one `defmt` frame.** The `units` of the [[stream head]] is therefore the number of frames in an item. Its `lost` is the exact number of log messages that the host won't get. An item never holds half a frame. A decoder fed one item after the other therefore never loses sync, also with raw encoding and after a loss.

The timestamps are those of `defmt` (`defmt::timestamp!`), inside each frame, and the head's `t` stays off.

### Logs from before the host connects

The device starts the session of the [[stream]] at boot, without a host, and keeps logging into the store. A host that wants these logs **resumes** that session from its start. Opening the stream instead starts a new session and empties the store:

```rust
--8<-- "tests/log_defmt/src/lib.rs:status"
--8<-- "tests/log_defmt/src/lib.rs:resume"
```

The backlog arrives as the [[backfill]] while new logs come live; see [stream reliability](../nomicon/stream_loss.md). When the store is full, its `FullPolicy` decides what goes. With `DropOldest` it keeps the latest logs, which matter most after a fault, and the host gets the dropped ones as one gap. A store on SD or NOR flash (`LogStore` of `ww_stream`) keeps the logs across reboots and power cuts, with nothing changed in the API.

### Decoding on the host

`defmt-decoder` does the decoding. `Table::parse(&elf)` reads the table, and a [[stream]] decoder fed with the bytes of each item yields frames until it needs more bytes. `examples/defmt_log` is a complete host program. It reads `DEFMT` and refuses an ELF whose [[build id]] differs from the device's, unless you pass `--force`. Then it resumes the session and prints the decoded frames and the gaps, for example:

```text
INFO  heartbeat 41
--- 312 log messages lost (Device) ---
INFO  flood 189 of 500
```

### The build id

The linker writes a [[build id]] into the note `.note.gnu.build-id` when asked with `-C link-arg=--build-id=sha1`. The id is a hash of the linked output, so it changes with every byte of code. A section in `memory.x` puts it into flash, where the firmware reads it at run time:

```text
SECTIONS {
    .note.gnu.build-id : ALIGN(4)
    {
        __build_id_start = .;
        KEEP(*(.note.gnu.build-id));
        __build_id_end = .;
    } > FLASH
} INSERT AFTER .rodata;
```

`ww_firmware_info::build_id()`, behind its feature `build-id`, reads the id between the two symbols. `examples_mcu/rp2` does all three steps, in `build.rs`, `memory.x` and `src/bin/usb_log.rs`. Without the note, `build_id` is empty and a host can only guess the ELF.

## The device side: `ww_defmt_logger`

`defmt` allows one global logger, which any context calls, interrupts included, and which can't wait. The store of a [[reliable stream]] is async. `ww_defmt_logger` sits between them:

1. `global_logger!(LOG, 4096)` makes a `DefmtLogger` with a ring of 4 KiB the `#[defmt::global_logger]`. A `defmt` macro takes a critical section, as `defmt-rtt` does. It encodes the frame into the ring and, with the feature `rtt`, into an RTT up channel. The logger commits the whole frame at once. It drops and counts a frame that doesn't fit the free space or is longer than 512 bytes.

    The copy to RTT never blocks, also when a probe sets the channel to blocking on attach, as `probe-rs` does. Each frame goes to the channel in one write, whole, or is skipped when the channel has no room (`LOG.rtt_skipped()`). The firmware thus runs the same with or without a probe, and the host never decodes half a frame.

2. `LOG.pump(&mut stream)` runs in the [[event]] loop and takes the committed frames out of the ring, without a critical section. It packs up to 512 bytes of whole frames into one `DefmtFrames` item, with `units` = frames, and pushes the item into the store of the [[stream]]. The frames that the ring dropped become the stream's `lost`, exactly where the ring dropped them.

```rust
--8<-- "examples_mcu/rp2/src/bin/usb_log.rs:logger"

--8<-- "examples_mcu/rp2/src/bin/usb_log.rs:boot_rtt"
--8<-- "examples_mcu/rp2/src/bin/usb_log.rs:boot_session"

--8<-- "examples_mcu/rp2/src/bin/usb_log.rs:event_loop"
```

* **RAM**: the ring, and about 1 KiB for packing an item. The ring size is a power of two, and each frame takes its encoded length plus 6 bytes. The ring only has to hold what the firmware logs between two pumps, and the store holds the rest.
* **Encoding**: `ww_defmt_logger::encoding()` tells which encoding `defmt` is built with, for `DEFMT`. With rzCOBS the very first frame after boot starts with an extra `0x00`, the resync byte of `defmt`, which decoders skip.
* **Contexts**: frames from an interrupt never interleave with a frame being written. A `defmt` macro inside a `defmt` macro panics, as with `defmt-rtt`. `defmt::flush()` doesn't wait, and only `pump` empties the ring.
* **Other global loggers**: none may be linked next to it, neither `defmt-rtt` nor the `defmt` feature of `rtt-target`.
* **Async [[server]]**: a reliable stream needs `use_async = true`.

A test on the host has four threads log into a ring of 512 bytes while another thread pumps. Every frame arrives whole and in order, and the received plus the lost frames are exactly what the threads logged. `rp2_usb_log` of `examples_mcu/rp2` logs over USB and RTT at once. Run it with `just run rp2 usb_log`, and on the host `examples/defmt_log`, with `--flood 500` to overload it.

## `LogText`

`LogText` is for firmware without `defmt`: the `log` crate on embassy or `std` targets, or ESP-IDF.

```rust
--8<-- "ww_log/src/lib.rs:log_text"

--8<-- "ww_log/src/lib.rs:log_record"

--8<-- "ww_log/src/lib.rs:level_filter"
```

* `records` - one record per message, with the record as the unit. The `t` of the [[stream head]] carries the device time of the record. Logs from before the host connects come the same way as with `LogDefmt`, by resuming.
* `level` - the device produces no records less severe than this (`LevelFilter::allows(severity)`). Filters compiled into the firmware still apply. Writing the level may fail with `CommonError::Unsupported` when the firmware sets it at compile time.

`Severity` and `LevelFilter` are complete as they are (`no_future_version`): they hold the five levels of `log`, `tracing` and `defmt`.

## Errors

`LogText` has no error type of its own, only the [common errors](ww_error.md). `Busy` means that another host has the log open, and `Unsupported` that the device logs elsewhere only. The error type stays an enum, so that variants can be added.
