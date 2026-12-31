---
level: basic
---

# ww_panel

`ww_panel` (STD-153) describes a control panel: what it shows, what a person can change, and in what order. A device
keeps the description in its flash and gives it to any host that asks. The host draws the panel with its own widgets,
so a device gets a usable screen without a program of its own on the PC. The same description also serves a module, a
program that runs beside the host.

A panel is data, not code. It names items of an API, such as the property `self.voltage`, and says how to show each one.
The host then reads and writes these items as any other [[client]] does, with the types, units, and limits that the API
gives them.

Two more crates belong to it. `ww_panel_kdl` (STD-154) reads and writes panels as text, and `ww_kdl` (STD-155) is the
part of it that other document formats can use.

## The text of a panel

People write panels in KDL (KDL Document Language) 2.0, a small text format of nodes, arguments, and properties. This
panel drives a bench supply:

```text
--8<-- "ww_panel_kdl/panels/supply.kdl"
```

The first block, `uses`, lists everything that the panel takes from somewhere else. The nodes after it are the panel
itself. A node starts with its kind and its id, such as `field set-v`. The id is unique within the panel and stays the
same between versions, because events and changes name a node by its id.

An item of an API is a path in quotes, such as `"psu.output.voltage"`. The first part says whose item it is: `self` for
the device that serves the panel, or the id of a `device` entry. An entry of `uses` is named without quotes.

### What a panel uses

| Word | What it declares |
| --- | --- |
| `device ID api=` | A device that the panel works with, by the name of its API crate |
| `track ID from=` | A signal that is recorded over time |
| `setting ID` | A setting of the module |
| `value ID holds= unit=` | A value of the module: a `number` (the default), a `bool`, or a `text` |
| `table ID` with `column ID label= unit=` | A table that the module fills |
| `call ID effect=` | Something the module does: `read`, `edit`, `destructive`, `actuate`, `outbound`, or `reset` |

A panel in the firmware of a device uses only the items of that device, which start with `self`. It needs no `uses`
block, and the check refuses one.

### What a panel shows

| Word | What a person sees |
| --- | --- |
| `section`, `row`, `tabs` | A titled group, a line of nodes side by side, and one page for each child |
| `grid columns=` | Cells in columns; each child says its `column`, `row`, `column-span`, and `row-span` |
| `free area-width= area-height=` | An area of a fixed size; each child says its `x`, `y`, `width`, and `height` |
| `text says=` | A few sentences |
| `reading of= digits= warn-above= warn-below=` | A value that only shows |
| `field to= min= max= step=`, `slider ...` | A number to type or to drag |
| `switch to=` | On or off |
| `choice to=` with `option VALUE label=` | One value of a few |
| `button does=` | Something to start |
| `progress of= min= max=`, `status of=` | A bar, and a state |
| `chart of= span=` | A track over the last time span |
| `table of=`, `settings` | A table of the module, and the form of its settings |
| `canvas draws=` | A drawing of the module: `marks` or a `picture` |

Each of them may have a `label` (a `title` for the ones that hold others) and a `help` text. A button and every other
node that a person can use may also have up to eight lines `off-when`, each with a sentence that says why:

```text
off-when "psu.output.enabled" is=#false why="Switch the output on first"
```

The node is off while any of its conditions holds, and the host shows the sentence. The tests are `is`, `is-not`,
`above`, and `below`.

### Numbers and units

A number may carry its unit in parentheses, as in `(mV)10`. The unit is any symbol that `exact_units` knows, with its
prefixes. KDL doesn't allow a slash in a bare word, so a unit such as `("mV/min")20` needs quotes. The crate stores the
exact decimal digits. Nothing passes through a floating-point number, and a panel that is read and written comes back
unchanged.

A temperature such as `(°C)70` is a point on a scale with its own zero. It is not the same as a difference of 70 K, so
the check refuses a comparison between the two.

### Grids and free areas

The order of the children is always the order of the keyboard focus, whatever their places are.

- In a `grid`, columns and rows count from 1. Two children may not cover the same cell, and none may reach past the
  last column.
- In a `free` area, places are in points, the size of a pixel on a plain screen. A child stays inside the area.
  Children may overlap, and a later one lies above an earlier one. A host with less room scales the area or scrolls.

A child of either one must have a place, and a child of any other node must have none. A host that doesn't know a grid
or a free area shows the children in their order, as in a section.

### Errors

An error names the line and the column, and says what would be right:

```text
line 2, column 33: `caption` has no meaning here
```

A word that nobody asks for is always an error, so a typing mistake never goes unnoticed.

## A device that serves a panel

A build script compiles the text into a constant. The parser runs on the PC only, and nothing of it reaches the
firmware:

```rust
--8<-- "tests/panel/build.rs:build"
```

The firmware includes the file and gets a `StoredPanel`: the id, the title, a hash, and the bytes of the description.
The device puts the trait `Panels` into its API:

```rust
--8<-- "ww_panel/src/serve.rs:panels"
```

It then answers from flash. The description goes out in pieces of at most 128 bytes, so the device needs no copy in
RAM:

```rust
--8<-- "tests/panel/src/lib.rs:serve"
```

A host reads `panel[]` first. The hash tells it whether it has the description already, for example from the last time
the device was connected. Only a new hash needs the stream:

```rust
--8<-- "tests/panel/src/lib.rs:fetch"
```

The hash finds a description again. It doesn't prove who wrote it, so a host checks what arrives, as the example does.

## Values of a module

A panel that binds only to items of a device needs nothing more. The optional group `live` is for values that belong to
no API, such as the `energy` entry above:

- `changes[]` is a [[stream]] of batches. Opening it opens the panel, and the first batch holds every value. A host
  applies a batch whole or not at all.
- `act` tells the module that a person pressed a button or set a value. It answers at once, and refuses with a sentence
  for the person.

`check_batch` and `check_event` judge both against the panel.

## A microcontroller that draws a panel

Firmware with a display can draw a panel itself. `PanelReader` walks the bytes where they are, in flash, one node at a
time:

```rust
--8<-- "examples_mcu/mcu_qemu/src/bin/panel_reader.rs:walk"
```

`drawn` takes a function that says which kinds this firmware can draw. It passes over the others and still gives the
children of a container that it doesn't know. The iterators `nodes`, `uses`, and `units` give whole decoded entries
instead, which takes more stack.

The stack that the walk takes does not grow with the panel, because it holds one node at a time and the open containers
have a fixed limit. On a Cortex-M3 at opt-level `z` with fat link-time optimization, the walk above takes 696 B for a
panel of 20 nodes, and the same for one of 500. The test `just test-panel-stack` measures it in QEMU.

## Older and newer versions

The bytes are the [[evolvable]] types of this crate, and each node is stored with its length. A reader skips a kind of
node that it doesn't know, and reads the one after it. The host shows a note in its place.

A node can also say the version of the words that a reader must know to show it right (`needs`). This is for a new
field that changes what an old kind means. `Node::is_understood` answers for both cases, and a control that is not
understood stays off.

A path names an item by its current name. When a new version of an API renames an item, the client does not find it by
its old name, so the panel needs the new name too.

## Limits

A description may come from anywhere, so each number has a limit, a constant in `ww_panel::limits`. `check` takes any
bytes, tests them against all of these limits, and never panics. The main ones are:

| What | At most |
| --- | --- |
| Description from a device, from a program | 8 KiB, 64 KiB |
| Nodes, levels of nodes | 512, 6 |
| Used entries, units | 255, 64 |
| Columns and rows of a grid, cells under one child | 24 and 512, 24 each way |
| Side of a free area | 4,096 points |
| Conditions of a node, options of a choice | 8, 64 |
| Id, label, help text, text block | 48 B, 120 B, 300 B, 2,000 B |
| Columns and rows of a table | 32 and 1,000 |
| Panels of one device or module | 16 |

`Limit` and `RateGate` serve the limits that a host counts itself, such as 30 batches in a second.

## Other documents

A crate with a document format of its own can use `ww_kdl`. It knows nothing of panels: it reads KDL strictly, gives
numbers with units, and names the line and column of each error. This is a window layout:

```rust
--8<-- "ww_kdl/tests/it/layout.rs:layout"
```

`Text::parse` takes the limits on size and nesting. `Words` gives each argument and property by name, and `finish`
refuses the ones nobody asked for. `Writer` writes the same documents.
