---
level: advanced
---

# `ww board` { #ww-board }

`ww board` works with [`ww_board_info::BoardInfo`](ww_board_info.md) wherever it is in the API of the device, through a
global trait [[attachment]]. Like `ww info`, it works whatever the API and its version. `ww board rework set` and
`clear` [record a rework](ww_board_info.md#recording-a-rework) that was done on the bench:

```ww
$ ww board rework set 7
✔ applied rework(s) 7; the board runs on it from the next boot

$ ww board rework set 9
Error: unknown rework 9: this firmware knows 1-5, 7, 8; update firmware first

$ ww board rework clear 5,8 --dry-run
? would undo rework(s) 5, 8 (dry run, nothing written)
```

The numbers are comma separated (`7` or `1,3,5`), and the command stores all of them or none, as `set_reworks` does.
`--dry-run` checks every number without storing anything. `ww info` shows the record that `set` and `clear` leave, as
the board boots on it. `ww info` reads it once for each [[connection]].

```text title="ww board --help"
--8<-- "docs/generated/cli/board.txt"
```

```text title="ww board rework --help"
--8<-- "docs/generated/cli/board_rework.txt"
```

```text title="ww board rework set --help"
--8<-- "docs/generated/cli/board_rework_set.txt"
```

```text title="ww board rework clear --help"
--8<-- "docs/generated/cli/board_rework_clear.txt"
```

## `ww board rework allow` and `disallow` { #ww-board-rework-allow-disallow }

On a board that is already in its boot ROM (BOOTSEL or the STM32 bootloader), `allow` stores an allowance. It lets the
installed image run with reworks that it does not know (STD-101), and `disallow` clears it. It is the fallback, after a
flash, to the [`--allow-unknown-reworks`](cli_dfu.md#checking-the-boards-reworks) of the flashers.

```ww
$ ww info -s E661
...
Verdict    refuses to boot: unknown rework(s) 9 (blink code 1); flash a firmware that knows it, or `ww board rework allow 9`

$ ww board rework allow 9 -s E661
✔ rework(s) 9 allowed for image 5e5e5e5e5e5e5e5e

$ ww board rework disallow -s E661
✔ the stored allowance is cleared
```

The numbers of `allow` must cover every rework that `ww info` lists as unknown there. Covering more is fine; the
command refuses fewer and names what is left out. The allowance holds the [[build id]] of the installed image, read
from its `.note.gnu.build-id` section, and the command refuses an image without one. A different image flashed later
ignores the allowance, and the next flashing by `ww` that needs no allowance clears it.

The device decides the guard once, at boot. `ww info` therefore shows the new verdict only after a reboot into the
image: `ww dfu rp reboot -s SERIAL` on an RP2350, a power cycle or reset on an STM32.

```text title="ww board rework allow --help"
--8<-- "docs/generated/cli/board_rework_allow.txt"
```

```text title="ww board rework disallow --help"
--8<-- "docs/generated/cli/board_rework_disallow.txt"
```

## `ww info` in the boot ROM { #ww-info-in-the-boot-rom }

A board may sit in BOOTSEL or in the STM32 bootloader because it refused to boot on a rework that it does not know
(STD-101). There, [`ww info`](../reference/cli/info.md) reads the image in flash and the bench record through the ROM
instead. It reads them the same way as [the rework check](cli_dfu.md#checking-the-boards-reworks) of the flashers:

```ww
$ ww info -s E661
Image      build id 5e5e5e5e5e5e5e5e, boards B200 A, B200 B
Board      B200 A rev A, reworks applied 1, 5, 9
Allowance  none
Verdict    refuses to boot: unknown rework(s) 9 (blink code 1); flash a firmware that knows it, or `ww board rework allow 9`
```

[`ww board rework allow`](#ww-board-rework-allow-disallow) fixes it from here, without a reboot.
