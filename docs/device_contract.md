---
level: basic
---

# Device contract

The [[device contract]] is six `ww_stdlib` crates that every device implements, whatever it does. Together they answer
what a host, a tester's bug report or a production line asks of any unit:

* what firmware is this, and where is its ELF;
* what board, and which unit;
* what has it counted, and what did it log;
* why did it last reset.

One host tool asks the same questions of every device, because all of them implement the same global traits. Its
commands are [`ww info`](../reference/cli/info.md) and [`ww report`](cli_report.md).

| Question | Crate | Trait | What `ww` shows |
|---|---|---|---|
| What firmware, which build? | [`ww_firmware_info`](ww_firmware_info.md) | `FirmwareInfo` | name, version, git, build time, profile, **build id** |
| Why did it last reset? | [`ww_firmware_info`](ww_firmware_info.md) | `LastReset` | cause, boot count, fault registers, stack, panic message |
| Which board? | [`ww_board_info`](ww_board_info.md) | `BoardInfo` | name, revision and where it came from, variant, BOM, serial, optional list of reworks |
| Which unit? | [`ww_uid`](ww_uid.md) | `Uid` | chip id, MAC, ..., the first is the primary id |
| What did the user call it? | [`ww_user_info`](ww_user_info.md) | `UserInfo` | label and notes, whether they survive a power cycle |
| What has it counted? | [`ww_counters`](ww_counters.md) | `Counters` | the `cnt` counters, decoded with the ELF |
| What did it log? | [`ww_log`](ww_log.md) | `LogDefmt` | the stored `defmt` log, decoded with the ELF |

## Where to put them

[A device that tells about itself](device_info.md) puts the traits into a `Device` subtree of the API root. It serves
them from a [[simulated device]], a sensor node. Each trait goes in once, at any depth: `ww` finds it by its
[[global trait path]] ([addressing](../nomicon/addressing_paths.md)). `ww info` therefore works with any device, also
one flashed years ago.

`ww info` reports a trait that a device doesn't implement, or implements in an incompatible version, as such for that
part, and still shows the rest. Every item of the first four crates is a `const`, served from a value without a
[[handler]] ([const items](../api/properties.md#const-items)). A host reads each such item once per connection.

## Finding the ELF by build id

Three of the traits need the firmware's **ELF** on the host:

* `defmt` logs, because the format strings are in the ELF, not on the wire;
* `cnt` counters, because their names, types and units are in non-loaded sections of the ELF;
* a crash record, whose addresses only the ELF names.

A host finds the ELF by the firmware's **GNU [[build id]]**. The linker hashes the linked output, so the build id
changes with every byte of code. The device keeps it in flash, and the ELF keeps it in a note.

Three lines make a firmware report it:

1. The linker writes the note. In `.cargo/config.toml` (or the build's `RUSTFLAGS`):

    ```toml
    [target.thumbv8m.main-none-eabihf]
    rustflags = ["-C", "link-arg=--build-id=sha1"]
    ```

2. `memory.x` keeps the note in flash and names its bounds:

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

3. The firmware reads it where the traits ask for it, `ww_firmware_info::build_id()` (feature `build-id`). The same
   value goes into `FirmwareInfo::BUILD_ID`, `DefmtInfo::build_id` and `CountersInfo::build_id`, so each trait is
   usable alone. `build.rs` of the firmware calls `ww_firmware_info::build::emit()` for the rest of
   `FirmwareInfo::FIRMWARE` (see [`ww_firmware_info`](ww_firmware_info.md)).

Without the note the build id is empty. `ww` then can't tell which ELF belongs to the device: it uses only an ELF
passed with `--elf`, and says it couldn't check it.

## Where `ww` looks for the ELF

For each [[build id]] the device reports, in this order:

1. `--elf PATH`: used, and **refused** if its build id differs from the device's (`--force` to use it anyway).
2. The ELF directory: `<build id>.elf` in each directory of `WW_ELF_PATH`, then `~/.cache/ww/elf`.
3. The ELFs of the cargo project in the current directory (`target/`), the one with that build id.

Nothing is found by guessing: when no ELF has the device's build id, the parts that need one say so and name the
places searched. `--force` takes the newest binary under `target/` instead, with a warning.

The ELF directory is filled with `ww elf add`:

```sh
ww elf add target/thumbv8m.main-none-eabihf/release/usb_io_fw   # one ELF, stored as <build id>.elf
ww elf add usb_io_fw-0.5.0-elf.tar.zst                          # a whole release
ww elf id usb_io_fw                                             # its build id, and whether it is in the directory
```

`ww elf add` and `cnt elf add` are the same code (`cnt_core::elf`), they fill one directory.

## The release archive

A firmware release ships **one archive of all its ELFs**, not loose files: `<firmware>-<version>-elf.tar.zst`, with
every board variant and profile of the release. A tester who got a bug report from a unit runs `ww elf add` on the
archive of the version printed in the report. From then on, `ww report` finds the right ELF by [[build id]].

```sh
# at release time, in the firmware's repo: every ELF of the release, and a plain list of build ids to read
for elf in release/*.elf; do echo "$(ww elf id $elf) $(basename $elf)"; done > index.txt
tar --zstd -cf usb_io_fw-0.5.0-elf.tar.zst index.txt release/*.elf
```

`ww elf add` reads each ELF's build id from the ELF itself. It ignores a file in the archive that is not an ELF, such
as the index or notes. It lists an ELF without a build id as skipped. The version a unit runs is in its report
(`FirmwareInfo::FIRMWARE`), which says which archive to fetch.

## `ww info`

```text
$ ww info --serial 4B333720
API        usb_io_api@0.5.0 (wire w2.3)
Hello      framer=1 link=1 shrink_wrap=1 api_model=1
Firmware   b200_usb_io 0.5.0 (a1b2c3d-dirty, built 2026-10-03 18:20), release
Build id   28a4e144e867138da2cccccd14e3e6baa2c78fbc
Board      rePort rev B (strap 2), BOM std, serial RP-0042
Ids        chip e6613871235b1c2d (internal, primary)
Label      "bench 2", notes "DUT of the CAN test" (kept over power cycles)
Last reset Panic, boot 3 since cleared, ran 2.5 s
            message: index out of bounds
```

`--format json` gives the same data as JSON, where each part is
`{"status": "value" | "not_implemented" | "error", ...}`. It needs no ELF and no user API. The crate version after
`API` is for display only; [link setup and `#[since]`](ww_version.md) decide on `wire w2.3`. `Hello` lists the
per-layer [[generations]] this connection agreed on ([the frozen hello](../advanced/link_sessions.md#the-hello)).

## `ww report`

`ww report` is `ww info` plus the counters, the stored log and the last reset's addresses named with the ELF. It writes
one file that a tester sends along with a bug report:

```sh
ww report --serial 4B333720 -o report.md
```

It has the sections of the output above, then:

* **Last reset**: the crash's call chain as `file:line` frames, decoded with the ELF of the firmware that *crashed*.
  The record carries that firmware's [[build id]], since it may be older than a later update; see
  [below](#crash-call-chain).
* **Counters**: every `cnt` counter of RAM and backup with its value and unit, decoded with the ELF.
* **Log**: what the device's log store holds, from the first message since boot, decoded with `defmt`; gaps are
  shown where the device dropped messages. Reading it does not empty the store.

### Crash call chain

Release firmware built with `-Zlocation-detail=none` saves a few kilobytes of flash but has no `file:line` in its
panic messages. The record's addresses are then the only way back to where it panicked. `ww report` turns them into frames with the ELF's DWARF
(`ww_report::crash`, CLT-59):

* a fault's `pc` is looked up as it is, its `lr` and the stack words as return addresses, at the `BL` / `BLX` before
  them;
* stack words that are not return addresses are dropped. A return address has the Thumb bit set, points into
  `.text` and follows a `BL` or `BLX` in the ELF's code. For a panic, `bedrock_crash` already keeps only
  such words; a fault's raw stack words are filtered on the host;
* each address shows the functions inlined there too, innermost first, with shortened paths
  (`core/src/option.rs`, `embassy-usb-0.6.0/src/lib.rs`, `ww_device/src/server.rs`);
* the panic machinery (`core::panicking`, `unwrap_failed`, `Option::unwrap`, the panic handler, `bedrock_crash`, defmt's
  `panic!`) is passed over, and the first frame past it is the **panic site**.

```text
Panic site: crash_fw::ratio at src/main.rs:12:22

stack 0x08000099  core::panicking::panic at core/src/panicking.rs:150:5
stack 0x080000a9  core::option::unwrap_failed at core/src/option.rs:2253:5
stack 0x0800007b  <core::option::Option<u32>>::unwrap at core/src/option.rs:1016:21 (inlined)
                    crash_fw::ratio at src/main.rs:12:22  <- panic site
stack 0x08000027  Reset at src/main.rs:38:13
(3 stack words are not return addresses)
```

A stack scan without frame pointers is a heuristic. A stale return address left in unused stack space passes too,
so the chain is only a likely one. An ELF without debug info still gives function names from its symbol table. Other
host tools call the same code: `Symbolizer::load(elf)?.symbolize(&CrashAddresses::from_record(&record))` gives
`CrashFrames` (serializable, the `crash` part of `ww report --format json`).

A part that needs an ELF it couldn't get says why, and the rest of the report is still complete. A tester without the
archive therefore still sends something useful. `--elf`, `--force` and `--format json` behave as for
[`ww counters`](ww_counters.md#on-the-host).

The log is a [[stream]], opened on the trait's absolute path in the device's API. The host finds that path in the
device's [[introspection]] data and needs no API of its own. The log is the one part where `ww report` is more than
global trait calls.

## On the host (Rust)

`ww_report` is the library behind both commands:

```rust
let device = DynClient::from_config(config).connect().await?;
let contract = ww_report::clients::Contract::new(&device);   // keep it: dropping it disconnects the device
let report = ww_report::report::collect_report(&contract, &ReportOptions::default()).await;
println!("{}", ww_report::report::render_report(&report));
```

`tests/device_report` runs it against a mock device implementing every trait of the contract.
