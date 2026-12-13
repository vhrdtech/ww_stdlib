---
level: advanced
---

# Recording on the device

Some data matters most when no computer is connected, such as the moments before a fault on a test drive. A [[recorder]]
is a device that logs its own [[streams]] to an SD card or a flash chip. `ww_recorder` is the standard API for
controlling one. This chapter shows how to ask a recorder about its card and how to format the card. It also shows how
to mark the parts of the log that matter; the next chapter covers [[tracks]], settings and small firmware builds.

The examples come from the tests of the crate `recorder_groups`. A simulated recorder serves the smallest form of the
API, and a generated [[client]] calls it. Run the tests from a checkout of the `ww_stdlib` repository:

```sh
cargo nextest run -p recorder_groups
```

## What a recorder logs

A [[track]] is one [[stream]] that a trait of your device's API declares, such as `can[1].rx`. The [[recorder]] logs the
items of that stream as they come. The API of the recorder carries control and no data. A host reads the items back
through the same [stream](../api/streams.md), which the recorder serves from its log. A computer can also decode the
card directly, because the card stores the API description of the device.

Nothing in the API is specific to one logging engine. A device with a card, tracks and a ring that overwrites its
oldest data can serve it, and the [logring](../logring.md) engine is one such design. A computer can also record the
streams of a device into a [tape](../tapes.md), without this API.

## What is the recorder doing?

Three calls answer most questions. `status` describes the [[recorder]], `card` describes the card, and `prepare_format`
is the first half of a format:

```rust
--8<-- "ww_recorder/src/lib.rs:read"
```

The `state` field of the status is the one to show first:

| `State`                  | Meaning                                                                       | What a user interface offers                  |
|--------------------------|-------------------------------------------------------------------------------|-----------------------------------------------|
| `NoCard`                 | the slot is empty                                                             | "insert a card"                               |
| `NeedsFormat`            | the card has no log, because it is new or comes from another system           | a format                                      |
| `Unbound { reason }`     | the log file is not where the device put it; nothing is overwritten           | creating the log file again, or a full format |
| `Formatting { percent }` | a card check or a format is running                                           | the progress                                  |
| `Logging`                | the recorder works                                                            | recording controls                            |
| `Full`                   | the ring is full and new items are refused and counted                        | a download, then a format                     |
| `Failed { reason }`      | a write failed or the card was removed, so logging is off                     | a check of the card                           |

A later version of the API can add a state, and an older host still decodes the status. A **session** is the span
between two boots, numbered for the life of the card. The status carries the session of this boot and the running
[[recording]]. It also gives the device time of the newest record and how much of the ring holds data.

`card` returns `None` when the slot is empty. Otherwise it returns the kind, capacity, product name, manufacturer and
serial number of the card. It adds what the card reports about its write units and its speed. The speed class (`C10`),
the UHS grade (`U3`) and the video class (`V30`) are each `None` when the card reports none. It also says what is on
the card and holds the result of the last check that [formatting](#formatting-a-card) ran.

The test asks the minimum recorder for its status and its card, and then tells it to write out its data:

```rust
--8<-- "tests/recorder_groups/src/lib.rs:ask"
```

## Formatting a card

A format erases a card, so it takes two calls, and the second call needs a value that the first one returned:

```rust
--8<-- "ww_recorder/src/lib.rs:format"
```

1. Call `prepare_format` with a `FormatAction`: `Format` erases everything, and `RecreateRing` creates the log file
   again and keeps the other files. This call writes nothing.
2. Show the user the `FormatOffer` that it returns. The offer names the card and the number of bytes that would be
   erased. It says whether the card holds logged data or files of its own. It also gives the limits for the region that
   the user can write files to.
3. Call `format` with the token of the offer and the size of that region, or `None` for the default size.

The token works once, only for the card that the offer was made for, and only for a limited time. A stale or foreign
token is refused with `BadToken`. During the format, logging stops and `status` reports `Formatting`.

`format` starts with a **card check**, which overwrites the card. The check finds a fake card, which reports more
capacity than it has. It also measures the sequential write speed and the longest pause of the card, and it finds the
best write size. The result is in the `check` field of the card facts, with a rating:

| `Rating`    | Meaning                                                                             |
|-------------|-------------------------------------------------------------------------------------|
| `Good`      | the card keeps up with the configured data rate, also across its pauses             |
| `Marginal`  | it keeps up on average, but its longest pause can overflow the buffer of the device |
| `TooSlow`   | it is slower than the data rate, so data will be lost                               |
| `Unchecked` | no check has run                                                                    |

A card that fails the check is refused with `CardFailed`, and nothing is formatted. A device without a user interface
can run the same two calls from a long press of a button.

## Labelling spans of the log

A [[recording]] is a labelled span of the log, with an identifier that counts up for the life of the card:

```rust
--8<-- "ww_recorder/src/lib.rs:recording"
```

A call or a button starts a recording, and a call, a button or a time limit stops it. What a recording means depends on
the recording mode in the settings:

- In `Continuous` mode, the default, the [[recorder]] logs all [[tracks]] all the time. A recording only marks a
  span, so `pre_trigger` can move its start back by that long at no cost.
- In `Triggered` mode, the recorder writes tracks only inside recordings. A pre-trigger then needs a buffer in memory
  for every track, and a device without one answers `Unsupported`.

<figure class="vz-figure" markdown="0">
--8<-- "docs/figures/recorder_log.svg"
<figcaption>In <code>Continuous</code> mode, every track is in the log. A recording labels a span of it, and a marker labels one moment in track 0.</figcaption>
</figure>

`recordings` lists the recordings from oldest to newest, eight at a time. Pass the last identifier that you received
to get the next page, and `0` for the first page.

Each entry says what started the recording, when it started, how long it ran, why it stopped and how many bytes it
covers. A recording whose data the ring has overwritten is not listed. A device may continue a recording after a power
cut. If it does not, the recording ends with the reason `Reboot`.

## Marking a moment

A [[marker|recorder marker]] is a single moment that you want to find again, such as a button press or a note from the
operator:

```rust
--8<-- "ww_recorder/src/lib.rs:marker"
```

The [[recorder]] writes a marker into [[track]] 0, the system track, at once and does not wait for the next write. A
marker has a kind, a `label` text of up to 64 bytes and an optional number. The kinds `Api`, `Button` and `Trigger` are
built in, and `User { code }` is for your application. [`ww_recorder/src/recording.rs`] defines the byte that the log
stores for each kind.

## Writing data out before a power cut

The [[recorder]] collects data in memory and writes it to the card in larger blocks, because that is faster. A power cut
loses what is still in memory. Call `sync` before a planned power-off, or when your supply voltage starts to fall:

```rust
--8<-- "ww_recorder/src/lib.rs:sync"
```

The reply arrives when the data is on the card.

## Where to go next

- [ww_recorder reference](ww_recorder_reference.md) lists the traits, their types and the error.
- [Tracks and recorder settings](ww_recorder_tracks.md) covers what each [[track]] can be told to do and how to leave
  parts of the API out of small firmware.
- [Metadata](../api/metadata.md#track-how-a-stream-is-recorded) explains how an API marks the layout of a recorded
  [[stream]].
