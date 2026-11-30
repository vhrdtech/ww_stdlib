---
level: advanced
---

# `ww counters` { #ww-counters }

`ww counters` reads the `cnt` counters of any device that implements [`ww_counters::Counters`](ww_counters.md) anywhere
in its API (a global trait, as for `ww dfu`). It decodes them with the ELF file of the firmware, which it finds by the
[[build id]] that the device reports. It shows them with the same views as `cnt` over a [[debug probe]].

```ww
$ ww counters --serial 4B333720
Using ELF target/thumbv8m.main-none-eabihf/release/usb_io_fw
📍 RAM counters at 0x20000000, 64 B
INFO  boots         3
...
```

`read` is the default and prints all counters once. `watch` prints all counters, then each change until `q` or Ctrl+C,
with `reset` or `decrease` marked. `tui` shows a table for each buffer, in which `r` and `R` reset the RAM and the
backup counters. `reset` zeroes the RAM counters, and with `--bkp` the backup ones too. `info` shows the buffers, the
`cnt` format, the build id and the ELF that matches.

Without `--elf`, the ELF comes from `WW_ELF_PATH`, the ELF directory `~/.cache/ww/elf` (filled by
[`ww elf add`](../reference/cli/files.md#ww-elf) or `cnt elf add`), or `target/` of the Cargo project in the current
directory. `--elf PATH` names it. The command refuses that file when its build id differs from the one of the device, unless you
add `--force`. [ww_counters](ww_counters.md#on-the-host) explains the search.

```text title="ww counters --help"
--8<-- "docs/generated/cli/counters.txt"
```

```text title="ww counters read --help"
--8<-- "docs/generated/cli/counters_read.txt"
```

```text title="ww counters watch --help"
--8<-- "docs/generated/cli/counters_watch.txt"
```

```text title="ww counters tui --help"
--8<-- "docs/generated/cli/counters_tui.txt"
```

```text title="ww counters reset --help"
--8<-- "docs/generated/cli/counters_reset.txt"
```

```text title="ww counters info --help"
--8<-- "docs/generated/cli/counters_info.txt"
```
