---
level: advanced
---

# `ww pins` { #ww-pins }

`ww pins` runs pin tests on any device that serves [`ww_pin_diag::PinDiag`](ww_pin_diag.md), wherever it is in its API.
The command finds it through the [[introspection]] data of the device, and `--at diag.pins` picks one when there are
several. `ww pins list` shows the points and what each can do, and `ww pins test` tests them:

```ww
$ ww pins test GPIO0..=GPIO2,DET,LED --plan b200a.toml
ID  NAME   GROUP  PULLS                    GND          SUPPLY       SHORTED TO  NOTES
P0  GPIO0  mcu    floating ✗ want pull-up  ok           ok           GPIO1
P1  GPIO1  mcu    floating                 ok           ok           GPIO0
P2  GPIO2  mcu    held low                 SHORT        ok           ok
P3  DET    mcu    not checked              not checked  not checked  ok          no internal pulls; can't drive high; can't drive low
P4  LED    mcu    refused                  refused      refused      refused     in use by indication
5 points: 1 short(s) to GND or the supply, 1 short(s) between points, 1 expectation(s) not met
```

## What the tests do

Each point gets only the tests that its capabilities allow:

1. **Pulls:** the device makes the point an input with the pull-up, then with the pull-down, each after driving the
   opposite level. The result is an external pull-up, a pull-down, floating, or held high or low when the point also
   has a short to that rail.
2. **GND:** the device drives the point high weakly and reads it back; a low level is a short.
3. **Supply:** the device drives the point low weakly and reads it back; a high level is a short.
4. **Shorted to:** the device drives each point low alone while the others are on pull-up, then high alone while the
   others are on pull-down. A point that follows is on the same net.

Outputs that the device cannot read back, such as those of a shift register, are sources only. So
`ww pins test 'chain.*,mcu.*'` shows which pins of the microcontroller each output reaches. A test that a point cannot
do says `not checked`. A refusal of the firmware (`not capable`, `in use by ...`, `refused: <rule>`) says `refused`,
with the reason under `NOTES`; neither stops the test.

The command gives every point back with `release_all` at the end, also on Ctrl+C and on errors. The exit code is 0 when
nothing has a short and, with a plan, the board meets every expectation. It is 1 otherwise.

## Plan files

A plan file lives in the repository of the firmware, one for each board revision:

```toml
target = "diag.pins"

[[point]]
names = ["GPIO3..=GPIO7"]      # names, ids, ranges and globs, as on the command line
expect = "pull_up"             # pull_up, pull_down, floating, held_high, held_low
[[point]]
name = "GPIO2"
expect = "floating"
[[point]]
name = "GPIO0"
allow = ["read"]               # read, pull_up, pull_down, drive_low, drive_high: only narrows

[shorts]
among = ["GPIO0..=GPIO8"]      # the points tested against each other (default: all tested points)
same_net = [["GPIO26", "GPIO34"]]  # one net: connected is right, not connected is a fault
```

An entry that names a point exactly wins over a range or a glob for `expect`, and a later entry wins over an earlier one.
The `allow` lists of all matching entries apply.

`--save` on a board that you know is good fills `expect`. An existing file keeps its comments and order. A point whose
`expect` differs moves out of a `names` list into an entry of its own. After that, `ww pins test --plan FILE` is the
pass or fail test. `--save` does not record which points share a net, so put real nets into `same_net` by hand.

Point names complete live from the device, which the environment variables and `ww.toml` select. A firmware may send
names as string ids ([`ww_interned`](ww_pin_diag.md#ww_interned)). They show as `#17`, and you select them that way.
`ww` does not look them up in the ELF file of the firmware yet (STD-48).

```text title="ww pins --help"
--8<-- "docs/generated/cli/pins.txt"
```

```text title="ww pins list --help"
--8<-- "docs/generated/cli/pins_list.txt"
```

```text title="ww pins test --help"
--8<-- "docs/generated/cli/pins_test.txt"
```

## `ww pins tui` { #ww-pins-tui }

`ww pins tui` shows every point of the device live, laid out for each connector of a board preset.

Each pad shows the level read last (`●` high, `○` low, `×` refused). It also shows what the command set on it: `▲` or
`▼` driving high or low, `↑` or `↓` pull-up or pull-down, `→` input. The command reads all points every `--interval-ms`, 250 by default.
The line at the bottom gives the pad, its alias and board role, and the point with its level, state and capabilities.
It ends with what the last key did, or why the firmware refused.

```ww
PinDiag at (root) · NUCLEO-G0B1RE · 6 points · read every 250 ms · 1 set, x releases
┌─ CN7 ST morpho ──────────────────────┐ ┌─ CN11 SWD out ─┐ ┌─ CN6 power ─┐ ...
│        PC10  1  ○  ●▲  2 PC11        │ │   1 VDD_TARGET │ │   1 NC      │
│        PC12  3  ●      4 PD2         │ │   2 SWCLK      │ │   2 3V3     │
│         VDD  5         6 E5V         │ │   3 GND        │ │   3 PF2     │
```

| Key | What it does |
|---|---|
| arrows, `h` `j` `k` `l` | Move, across the edge of a connector into the next one on the board. |
| `Tab`, `Shift+Tab` | Next or previous connector. |
| `1`, `0` | Drive high or low (weakly after `w`). |
| `t`, space | Toggle: drive the opposite of what it drives or reads. |
| `u`, `d`, `n` | Input with pull-up, pull-down or no pull. |
| `w` | Weak drive on or off for the drives that follow. |
| `r` | Read all now. |
| `x` | Release all: every point back to its function. |
| `p` | Pause or resume reading. |
| `q`, `Esc`, `Ctrl+C` | Quit; the command releases every point, also on a signal or an error. |

The command shows a device without `PinDiag` but with [`ww_gpio`](ww_gpio.md) banks through those banks. Every pin of
every bank is a point, with arrays by their valid indices. Its name comes from its capabilities, or from bank and index
(`PA3`), and the bank is its group. The command saves the mode and pull of a pin when it first sets it, and puts them
back on release.

The GPIO of a device has no board rules, so nothing stops a drive that the board cannot take; that is what `PinDiag` is
for. Both work over any link that `ww` connects through: USB, UDP, WebSocket, or RTT through a [[debug probe]]
([`--rtt CHIP`](../advanced/other_connections.md#through-a-debug-probe)). RTT serves the Nucleo-64 boards, whose only
USB is the ST-LINK.

## Board presets

A preset is a board description of boardmap (the `bedrock_board` of embedded_bedrock), which `ww` reads as it is. `ww`
takes from it these parts and leaves the rest to boardmap:

- the `[board]` name and geometry;
- the connectors of `[[view.connector]]` (`ref`, `label`);
- `[aliases]`;
- `[pins]`: `role` (free, shared, taken or function), `short` and `note`.

The pads, their numbers, positions and nets come from the geometry JSON next to the preset. `ww` draws each connector as
it sits on the board, with the connectors one above the other in a column. A fitted solder bridge (an `SB*` footprint
whose value says `ON`) joins two nets. So a header pin on `NetCN7_38` is `PB12` when `SB3` is on.

A pad shows the point of the device named like its net or a joined net. Failing that, it shows the point named like the
alias of the net or its first word (`D13` for `PA5 = "D13 SCK"`). A panel of its own lists the points on no pad. Pins
that the preset marks as taken or function show red, shared ones yellow, and pads without a point dim.

A preset for `ww` alone may leave the geometry out and list the nets of each connector by pin number:

```toml
[board]
name = "my board"

[[view.connector]]
ref = "J1"
label = "J1 expansion"
columns = 2                     # pads per row, pin 1 top left
nets = ["PA0", "PA1", "GND", "3V3", "PB5", ""]   # "" for a pad without a net

[aliases]
PB5 = "LED"

[pins]
PA0 = { role = "shared", short = "BTN", note = "Button to GND, 10k pull-up" }
```

```text title="ww pins tui --help"
--8<-- "docs/generated/cli/pins_tui.txt"
```
