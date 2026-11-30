---
level: advanced
---

# `ww dfu` { #ww-dfu }

`ww dfu` updates firmware. Its subcommands work with any device that implements the [`ww_dfu`](ww_dfu.md) traits
somewhere in its API, whatever the API and its version. `ww dfu` connects without checking the user API. It calls the
trait through a [global trait path](../nomicon/addressing_paths.md), which the device resolves itself.

A `ww` built today can still
reboot a device whose firmware is years older. [`ww dfu rp`](#ww-dfu-rp) and [`ww dfu stm32`](#ww-dfu-stm32) flash a
chip through its boot ROM, with no WireWeaver on it.

```ww
$ ww dfu reboot --serial 4B333720
blinky_api@0.1.0 reboots into the updater
```

A device without `ww_dfu::BootControl`, or with an incompatible version of `ww_dfu`, answers that it does not implement
the trait. A [ww hub](../advanced/hub_sharing.md) may serve the device to other programs too. Then `reboot`, `flash`, `confirm`
and `revert` take it whole while they run ([exclusive access](../advanced/hub_claims.md#the-whole-device)). The
[[hub]] refuses the calls and writes of other programs with a message that names `ww dfu`, and does not steer the
clock of the device. `flash` keeps it across the
reset of the device into the trial.

An A/B device whose application takes updates itself has no updater of its own. `reboot --into updater` there goes to
the boot ROM of the chip (the ROM DFU of an STM32), and `ww dfu reboot` says so. On an RP2350 whose updater is the
boot ROM, [`ww dfu rp flash --wait --follow`](#ww-dfu-rp) then writes the new image and waits for the application to
come back. A single command that follows any device through its updater does not exist yet (CLT-21).

```text title="ww dfu --help"
--8<-- "docs/generated/cli/dfu.txt"
```

```text title="ww dfu reboot --help"
--8<-- "docs/generated/cli/dfu_reboot.txt"
```

```text title="ww dfu status --help"
--8<-- "docs/generated/cli/dfu_status.txt"
```

```text title="ww dfu confirm --help"
--8<-- "docs/generated/cli/dfu_confirm.txt"
```

```text title="ww dfu revert --help"
--8<-- "docs/generated/cli/dfu_revert.txt"
```

## `ww dfu flash` { #ww-dfu-flash }

`ww dfu flash` runs a whole update of a [chunky](https://github.com/romixlab/chunky_mcu_updater) device: delta, trial
and confirm. It runs `ww chunky flash` (the `chunky_ww_cli` of chunky_mcu_updater, part of `ww`) with the arguments
after `flash` and your [[device selection]]. The flags may come before `dfu` or after `flash` alike.
`ww dfu flash --help` therefore prints the help of chunky. A `ww` built without it runs the `ww-chunky`
[plugin](../reference/cli/plugins.md) from `PATH` instead, and says so when there is none.

It updates a device whose application serves `ww_dfu` with the `chunky_ww` of chunky (scenario `2C-APP-STEP`), with the
host library `chunky_ww_host`. The update goes in these steps:

1. Read what the device holds (`Inventory::chunks`).
2. Plan a delta against it: the device copies the [[image chunks]] that it already has, and only the rest travels.
3. Send the steps of the plan with as many in flight as the device takes, under a progress bar.
4. Have the device verify and stage the image, and reboot it into a trial.
5. Follow the device by serial number and wait until the new firmware confirms itself, or the device reverts to the
   old image.

```ww
$ ww dfu flash target/thumbv7em-none-eabihf/release/b135_fw -s 0B135A01   # abridged
note no --fw-version: sealed as 66052 (1.2.4), the running version + 1
plan 61 steps: 124 chunks copied on the device, 3 sent, 1 kept, 2 blocks erased
✔ staged in 1.9s: 7 KB over the wire for a 256 KB image
back running 66052 (1.2.4), Trial
✔ 66052 (1.2.4) runs and confirmed itself, 14.2s in all
```

The file is one of three kinds:

- an ELF, detected by its magic bytes, whose load segments lie in the `ACTIVE` slot of the device;
- an image already sealed for the device, as long as `ACTIVE`, with its descriptor;
- a raw binary payload.

The command first seals an ELF or a binary for the device, with its product id and seal scheme from
`UpdateNode::node`. It refuses an image for another product or scheme before it sends anything.

| Option | Default | Description |
|---|---|---|
| `--fw-version <V>` | the running version + 1 | Release version, a number or `x.y.z` (packed `major << 16 \| minor << 8 \| patch`). |
| `--product <ID>` | the device's | Product id; another one than the device's is refused. |
| `--counter <N>` | the device's floor | Anti-rollback counter. |
| `--key <FILE>` | | Release key (`chunky keygen`) for a device that checks Ed25519 signatures. |
| `--unsigned` | for an `unsigned` device | Seal without a signature; a device that checks signatures refuses it. |
| `--chip <NAME>` | by the layout id of the device | chunky chip preset, for a layout that this `ww` does not know. |
| `--in-flight <N>` | the device's | Most steps outstanding. |
| `--no-reboot` | | Stop after staging; `ww dfu reboot --into app` starts the trial. |

Each `ERASE` step waits for the slowest erase of one block of the part. An STM32H7 sector of 128 KiB takes up to 4 s,
and a single-bank part does not answer meanwhile. The reboot waits for the swap of the bootloader. When the device finds
that the `DFU` slot changed under the plan (`Error::Custom(1)`, chunky's `CUSTOM_NOT_BLANK`), the host reads it again
and plans again. After a lost reply, the host resumes from `Stage::progress`.

## `ww dfu rp` { #ww-dfu-rp }

The `rp` commands talk to the boot ROMs of the RP2040 and RP2350 in BOOTSEL mode over PICOBOOT. The device needs no
WireWeaver, and the host needs neither picotool nor libusb. Use them to flash an RP2350 whose application rebooted
itself into the boot ROM (`ww_dfu::BootControl::reboot`, see [`ww dfu reboot`](#ww-dfu)), and to follow it back into
the new firmware.

```sh
ww dfu rp list                                   # boot ROMs in BOOTSEL mode with their serial numbers
ww dfu rp info -s E661                           # chip id (RP2350)
ww dfu rp flash app.uf2 -s E661                  # erase, write, verify, reboot into the new image
ww dfu rp flash target/thumbv8m.main-none-eabihf/release/app -s E661  # an ELF works too, no objcopy needed
ww dfu rp flash app.uf2 -s E661640843522C2F --wait 10 --follow
ww dfu rp flash app.elf -s E661 --follow          # a running device: rebooted into BOOTSEL, reworks checked, written
ww dfu rp reboot -s E661 [--bootsel]             # reboot (RP2350), into BOOTSEL again with --bootsel
```

The file of `flash` is a UF2 (by its extension), an ELF (by its magic bytes, whatever the extension), or otherwise a
raw binary written at `--addr`. So `target/.../release/app` works straight from `cargo build`, without `objcopy` or
`elf2uf2`. The command writes an ELF at the physical (flash) address of its `PT_LOAD` segments. A segment that is not in
flash, as in an image for RAM only, is an error.

`--serial` selects the device as for other commands. Part of it is
enough when only one device matches, while `--wait` and `--follow` need the full one.
[Following a reboot](../advanced/follow_reboot.md) explains the steps.

```text title="ww dfu rp --help"
--8<-- "docs/generated/cli/dfu_rp.txt"
```

```text title="ww dfu rp flash --help"
--8<-- "docs/generated/cli/dfu_rp_flash.txt"
```

```text title="ww dfu rp list --help"
--8<-- "docs/generated/cli/dfu_rp_list.txt"
```

```text title="ww dfu rp info --help"
--8<-- "docs/generated/cli/dfu_rp_info.txt"
```

```text title="ww dfu rp reboot --help"
--8<-- "docs/generated/cli/dfu_rp_reboot.txt"
```

## Checking the board's reworks { #checking-the-boards-reworks }

A firmware never runs a board with a rework that it does not know. It refuses to boot, blinks an error code and goes
back to the ROM bootloader ([the rework guard](ww_board_info.md#the-rework-guard), STD-101). `ww dfu rp flash` and
`ww dfu stm32 flash` therefore check before they write, with the chip in its ROM bootloader:

1. Given the serial of a running WireWeaver device (part of it is enough), they reboot it into the boot ROM
   (`ww_dfu::BootControl::reboot(Updater)`). They wait for it (`--wait`, 10 s by default). They check a device that is
   already there as it is.
2. From the new image, they read its rework table, the place of its board record and its [[build id]].
3. They read the board through the ROM. First comes the table of the image in flash, with the name of the board. Then
   come the bench record and the allowance from the settings store. That is a PICOBOOT read on the RP2350 and a DFU upload on an STM32.
4. They compare. When the image lacks an applied rework, they show the list and ask. They store an allowance
   for the build id of the new image only if you agree, or if `--allow-unknown-reworks` names exactly those numbers.
   They write it through the ROM. Otherwise they clear a stored allowance.
5. They write the image.

The device checks the guard again at its own next boot. The new image may still lack a rework that the board has
applied, for example because an allowance did not cover it. Then `--follow` sees the device blink the error code and
land back in the ROM within about 12 s, and says so. [`ww info`](../reference/cli/info.md)
and [`ww board rework allow`](cli_board.md#ww-board-rework-allow-disallow) fix it from there.

```ww
$ ww dfu rp flash target/thumbv8m.main-none-eabihf/release/app -s E661 --follow
image 182304 bytes in 1 segment(s) from 0x10000000
✔ rebooting into BOOTSEL
found E661640843522C2F BOOTSEL
board B200 A, reworks 1, 5, 9, allowance none
warning the image doesn't know rework(s) 9 applied on the board: it refuses to boot unless they are allowed for image 5e5e5e5e5e5e5e5e
  rework 9: SD level shifter bypass
allow rework(s) 9 for this image and write it? [y/N] y
✔ rework(s) 9 allowed for image 5e5e5e5e5e5e5e5e
```

The titles of the reworks come from the running firmware when the flash starts from one. A board that is already in the
ROM shows the numbers.

The check also warns about an image for another board and about a table that it cannot read. It
warns about an image without a rework table too: built before the guard, it would run the board as built and ignore its
reworks. `--yes` writes those without asking. Without a terminal, the command answers no to every question, so a script
passes `--allow-unknown-reworks` or `--yes`. When neither image names exactly one board, `--board` names it.

An STM32 with readout protection does not let the bootloader read its flash. The command cannot check the board then,
and writes the image only with `--yes`. The image still refuses to boot on a rework that it does not know. The command
refuses a device whose updater is its own (not A/B): it updates with [`ww dfu flash`](#ww-dfu-flash).

## `ww dfu stm32` { #ww-dfu-stm32 }

The `stm32` commands talk to the STM32 system bootloader in DFU mode (the ROM DFU with the DfuSe extension,
`0483:df11`) through `stm32_dfu_host`. The device needs no WireWeaver, and the host needs no dfu-util. Use them to flash
an STM32 whose application rebooted itself into the ROM bootloader, and to follow it back into the new firmware.

```sh
ww dfu stm32 list                                 # bootloaders in DFU mode with their serial numbers
ww dfu stm32 info -s 3A0B                         # the alt settings and their memory layout
ww dfu stm32 flash bootloader.elf -s 3A0B         # erase, write, verify, jump to the start of flash
ww dfu stm32 flash bootloader.elf -s 3A0B1C2D4E5F --wait 10 --follow
ww dfu stm32 flash app.elf -s 3A0B --follow       # a running device: rebooted into the bootloader, reworks checked
ww dfu stm32 read 0x08060000 0x80 -s 3A0B         # hexdump; -o FILE writes the raw bytes
ww dfu stm32 erase --sectors 3..=5 -s 3A0B        # sectors by index (A..B excludes B, A..=B includes it)
```

`flash` checks the reworks of the board against the image in the bootloader first, as
[above](#checking-the-boards-reworks), with the same `--allow-unknown-reworks`, `--yes` and `--board`.
[STM32 system bootloader](../advanced/follow_reboot.md#stm32-system-bootloader) describes what the firmware does before
the reboot.

```text title="ww dfu stm32 --help"
--8<-- "docs/generated/cli/dfu_stm32.txt"
```

```text title="ww dfu stm32 flash --help"
--8<-- "docs/generated/cli/dfu_stm32_flash.txt"
```

```text title="ww dfu stm32 list --help"
--8<-- "docs/generated/cli/dfu_stm32_list.txt"
```

```text title="ww dfu stm32 info --help"
--8<-- "docs/generated/cli/dfu_stm32_info.txt"
```

```text title="ww dfu stm32 read --help"
--8<-- "docs/generated/cli/dfu_stm32_read.txt"
```

```text title="ww dfu stm32 erase --help"
--8<-- "docs/generated/cli/dfu_stm32_erase.txt"
```
