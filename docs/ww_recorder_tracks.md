---
level: advanced
---

# Tracks and recorder settings

The previous chapter controls the card and the log as a whole. This chapter covers the settings that decide how the
[[recorder]] writes and the facts and counters of each [[track]]. It ends with the parts of the API that small firmware
leaves out. The examples again come from the tests of the crate `recorder_groups`.

## Tuning how the recorder writes

All settings of the [[recorder]] are one [[property]]:

```rust
--8<-- "ww_recorder/src/lib.rs:settings"
```

| Field            | What it decides                                                  | Default                                   | Takes effect                  |
|------------------|------------------------------------------------------------------|-------------------------------------------|-------------------------------|
| `flush`          | how many bytes the recorder collects before it writes them       | 64 KB, or the best size of the card check | at once                       |
| `flush_interval` | how long data waits at most before the recorder writes it        | 1000 ms                                   | at once                       |
| `full`           | `DropOldest` overwrites the oldest data, `DropNewest` stops      | `DropOldest`                              | next boot                     |
| `mode`           | `Continuous` or `Triggered`, see recordings                      | `Continuous`                              | next boot                     |
| `usb_view`       | which folders and files the USB view of the log adds             |                                           | next refresh or mount         |

The `flush` size is a multiple of 512 bytes and of the write unit of the card. A larger size is faster on most cards and
loses more data in a power cut. Data that the last completed write put on the card is never lost. When the device next
opens the card, it counts what was still in memory. A value outside the limits is refused with the [[common error]]
`InvalidArgument`.

The test reads the settings, changes the flush size, and then works with a [[track]]:

```rust
--8<-- "tests/recorder_groups/src/lib.rs:tune"
```

## Working with a track

`track[]` is an [[array]] of the [[tracks]] of the current session. The index is the track number, and track 0 is
the system track, which holds [[markers|recorder marker]], [[recordings]], lost data and card problems. The
data tracks follow from 1. The set of valid indices changes only when the device boots. Each track serves this trait:

```rust
--8<-- "ww_recorder/src/track.rs:trait"
```

`info` says where the track comes from, in numbers only. It gives the path of the [[stream]] in the API of the device as
[resource identifiers](../nomicon/addressing_paths.md). It also gives a signature of the item type, a stable 64-bit
identifier and the nominal rate. The device holds no names. A host turns the numbers into names such as `can[1].rx` with
the API description of the device.

The three [[properties]] of a track decide what happens to its items:

- `enabled` turns the track off without removing it. The items of a disabled track are counted as lost. The system
  track cannot be disabled, and the test shows that the device answers with an error.
- `durability` is `Normal`, written with the next block, or `Immediate`, written after every item. Use `Immediate` for
  rare and important items, such as errors.
- `compression` is `None`, `Lz4` or `Heatshrink`. A device without compression leaves this property out.

The figure follows one item through these properties and the `flush` settings of the recorder.

<figure class="vz-figure" markdown="0">
--8<-- "docs/figures/recorder_write_path.svg"
<figcaption>An item waits in memory until the buffer holds <code>flush</code> bytes or <code>flush_interval</code> passes, unless its track is <code>Immediate</code>.</figcaption>
</figure>

`counters` of a track reports the following:

- how many records and bytes it stored;
- where its stream continues;
- up to which position the data is on the card, and up to which position the host has released it;
- how much was lost.

## Judging the card

The `counters` call of the [[recorder]] reports the totals. A status screen shows them, and they show whether a card is
good enough. They include the bytes written and how often the ring has overwritten a segment. They also count the torn
blocks found when the card was opened, lost items, slow writes, write errors and sessions. A card that falls behind
never loses data silently: it appears as counted losses and as entries in [[track]] 0.

## Showing the log over USB

Some [[recorders]] present their log as a USB drive that the computer can browse. The drive shows the log as
it was when the computer opened the drive. Call `refresh_usb` to make the computer open it again and see newer data.
A device without such a drive leaves the call out.

## Leaving parts out of small firmware

A small device may not need to format cards, keep [[recordings]] or count everything. The API therefore groups
its [optional items](../api/optional_items.md), and a device leaves out a whole group with one entry:

| Group            | Leaves out                               | A device without it                                     |
|------------------|------------------------------------------|---------------------------------------------------------|
| `formatting`     | `prepare_format`, `format`               | cannot prepare a card; the card is formatted elsewhere  |
| `recording`      | `recording_start`, `recording_stop`, `recordings` | logs one continuous span                       |
| `markers`        | `marker`                                 | has no moment to mark                                   |
| `track_settings` | `track[].durability`                     | writes every track the same way                         |
| `counting`       | `counters`, `track[].counters`           | has no status screen and does not judge its card        |
| `usb`            | `refresh_usb`                            | has no USB drive                                        |

`track[].compression` is optional on its own and belongs to no group. Every device keeps `status`, `card`, `sync`, the
`settings` [[property]], and `track[].info` and `track[].enabled`.

The test device leaves out every group. The paths start at the item of the API that holds the [[recorder]]:

```rust
--8<-- "tests/recorder_groups/src/lib.rs:omit"
```

Write `omit_if(..)` instead of `omit` to tie a group to a Cargo feature of your firmware crate.

## Writing the server

Generate the [[handler]] stubs with `ww api scaffold`, run from a checkout of the `ww_stdlib` repository:

```sh
ww api scaffold ww_recorder --root Recorder
```

The command prints the [[server]] struct, one stub for every handler and the matching `ww_codegen!` call. Add
`--omit formatting,recording` to leave groups out of the stubs as well.

## Changing the API later

No type of `ww_recorder` fixes its layout, so a later version can append fields and add enum variants without breaking
older hosts. A host reads a variant that it does not know as `Unknown`. Adding a [[method]] or an optional item also
keeps the [wire format](../evolution/rules.md) compatible. The version of the crate is the identity of the API, as for
every [API crate](../evolution/crate_layers.md).

## Where to go next

- [Counters](ww_counters.md) is the next chapter.
- [Metadata](../api/metadata.md#track-how-a-stream-is-recorded) explains how an API marks the layout of a recorded
  [[stream]].
