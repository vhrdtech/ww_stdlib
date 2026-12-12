---
level: advanced
---

# Counters

A counter is the cheapest way to learn how often something happened inside firmware, such as a retry or a checksum
error. The [`cnt`](https://crates.io/crates/cnt) crate declares such counters and reads them through a [[debug probe]].
`ww_counters` carries the same counters over WireWeaver, so you see them over USB, a network or any other link, in the
same views.

The examples come from the tests of the crate `counters`. A [[simulated device]] lays out its counters as a small test
firmware does, and the host decodes them with the executable file of that firmware. Run the tests from a checkout of
the `ww_stdlib` repository:

```sh
cargo nextest run -p counters
```

## Why the device sends raw words

`cnt` keeps its counters in two buffers of 32-bit words. The RAM buffer is zeroed at boot, and the **backup buffer**
lives in memory that survives a reset. A `u64` counter takes two words, the low one first.

The name, group, type, unit, severity and source location of each counter exist only in the symbol names of the linked
firmware, an ELF file. The linker also decides the word that each counter uses. Both exist only after the link, so the
firmware cannot contain them. The device therefore sends raw words, and the host decodes them with the ELF file, as
`cnt` does through a [[debug probe]]. The host finds the right file by the [[build id]] of the firmware, a hash that the
linker stores in the image.

<figure class="vz-figure" markdown="0">
--8<-- "docs/figures/counters_decode.svg"
<figcaption>The device sends only words. The host names them with the ELF file whose build id matches <code>INFO</code>.</figcaption>
</figure>

## The trait

A device serves one trait, [`Counters`](https://github.com/vhrdtech/ww_stdlib/blob/main/ww_counters/src/lib.rs):

```rust
--8<-- "ww_counters/src/lib.rs:trait"
```

| Item    | What it is                                                                                                    |
|---------|---------------------------------------------------------------------------------------------------------------|
| `INFO`  | a [constant](../api/properties.md#const-items): the `cnt` format version, the size and use of both buffers, the build id |
| `read`  | up to 64 words of one buffer from a word offset                                                               |
| `reset` | zeroes one buffer                                                                                             |
| `watch` | optional: changed words at a period, for links where polling costs too much                                   |

`read` never returns words past the used ones, so the last page is shorter and a read at the end is empty. A counter at
zero costs one byte on the link, because the words are variable-length integers. A page of 64 small counters takes about
80 bytes. `read` answers `Unsupported` for the backup buffer of a device without one, and `InvalidArgument` for an
offset past the used words. The device copies one page at once, so a page shows the counters at one moment.

`INFO.backup` is `None` on a device without a backup buffer. The [[build id]] is empty when the firmware does not keep
its note in flash; it is the same value as [`FirmwareInfo::BUILD_ID`](ww_firmware_info.md#build-id).

## Serving the counters

The helpers `read_words` and `reset_words` serve the two calls from the buffers of `cnt`. The [[server]] keeps a scratch
of 64 words, 256 bytes, and `read_words` copies one page into it. The test server keeps atomic words in static memory
in place of the buffers of `cnt`:

```rust
--8<-- "tests/counters/src/lib.rs:server"
```

The [[constant]] `INFO` depends on the layout that the linker chose, so the server supplies it from a function:

```rust
--8<-- "tests/counters/src/lib.rs:consts"
```

In firmware, `format` is `cnt::SIGNATURE_VERSION`, `ram` is
`BufferInfo::new(cnt::ram_used_words(), cnt::counters_ram_buffer())`, and `build_id` comes from
`ww_firmware_info::build_id()`. These functions need `cnt` 0.5 or later.

The `const_model` argument of the macro selects the function, and `omit` leaves `watch` out:

```rust
--8<-- "tests/counters/src/lib.rs:codegen"
```

## On the host

The command [`ww counters`](cli_counters.md) works with any device that serves `Counters` anywhere in its API, through a
[global trait path](../nomicon/addressing_paths.md). It reads `INFO`, finds the ELF file and shows the counters with the
views of `cnt`. The terminal view of the test device looks like this:

```ww
--8<-- "docs/generated/counters/tui.txt"
```

The host looks for the ELF file in this order:

1. The file that you name with `--elf PATH`. The command refuses it if its [[build id]] differs from the build id of the
   device, unless you add `--force`.
2. A file named `<build id>.elf` in the directories of `WW_ELF_PATH`, then in `~/.cache/ww/elf`.
3. The binaries under `target/` of the Cargo project, when you run the command inside the project of the firmware.

`cnt elf add` fills `~/.cache/ww/elf` from one ELF file or from the release archive of a firmware, and stores each file
under its build id. A device without a build id gets the newest file under `target/`, with a warning that it cannot be
checked. The host also compares the number of used words with the file, and refuses a file that needs more words than
the device uses. `cnt` applies the same build id check when it reads through a [[debug probe]].

A `u64` counter can tear when it carries between the reads of its two words. The host reads such a counter again when
its high word changed or its value went down, until the high word reads the same twice.

### Reading counters from your own program

`ww_report::counters_source` provides `WwSource`, a source of counter words for the `cnt_core` crate. It needs
the two calls of a generated [[client]], which you implement once:

```rust
--8<-- "tests/counters/src/lib.rs:device"
```

The test finds the ELF file by the [[build id]], checks it against `INFO` and reads the counters:

```rust
--8<-- "tests/counters/src/lib.rs:load"
--8<-- "tests/counters/src/lib.rs:read"
```

`cnt_core` decodes the words, and the `cnt_view` crate draws them.

## Changing the API later

`CounterBuffer` can never gain a variant, because `cnt` has exactly these two buffers. `CountersInfo`, `BufferInfo` and
`CounterChanges` are [[evolvable]] structs, so a later version can append fields. The calls fail only with
[[common errors]]. A new layout of the `cnt` buffers raises `cnt::SIGNATURE_VERSION`, which `INFO.format`
carries, and the host refuses a format that it cannot read.

## Where to go next

- [Device time and clock sync](../advanced/device_time.md) is the next chapter.
- [`ww counters`](cli_counters.md) lists every option of the command.
- [ww_counters reference](ww_counters_reference.md) lists the trait, its types and its errors.
