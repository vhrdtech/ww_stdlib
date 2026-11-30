---
level: advanced
---

# `ww report` { #ww-report }

`ww report` writes one text that a tester sends with a bug report: what [`ww info`](../reference/cli/info.md) shows,
plus the counters, the stored `defmt` log of the device, and the call chain of the last reset as `file:line` frames
([crash call chain](device_contract.md#crash-call-chain)), decoded with the ELF file.

The ELF file is found by the build id that the device reports ([where `ww` looks](device_contract.md#where-ww-looks-for-the-elf)).
A part whose ELF file is not found says so and names the places that were searched, and the rest is still there. `--elf`
names the file to use for everything, and is refused when its build id differs from the one of the device, unless you
add `--force`. Reading the log does not empty the store of the device.

```sh
ww report --serial 4B333720 -o report.md
```

```text title="ww report --help"
--8<-- "docs/generated/cli/report.txt"
```
