---
level: advanced
---

# `ww report` { #ww-report }

`ww report` writes one text that a tester sends with a bug report. It holds what [`ww info`](../reference/cli/info.md)
shows, plus the counters and the stored `defmt` log of the device. It ends with the call chain of the last reset as
`file:line` entries ([crash call chain](device_contract.md#crash-call-chain)), decoded with the ELF file.

`ww report` finds the ELF file by the [[build id]] that the device reports
([where `ww` looks](device_contract.md#where-ww-looks-for-the-elf)). A part whose ELF file is missing says so and names
the places that `ww` searched, and the rest is still there. `--elf` names the file to use for everything. The command
refuses that file when its build id differs from the one of the device, unless you add `--force`. Reading the log does not empty the store of the device.

```sh
ww report --serial 4B333720 -o report.md
```

```text title="ww report --help"
--8<-- "docs/generated/cli/report.txt"
```
