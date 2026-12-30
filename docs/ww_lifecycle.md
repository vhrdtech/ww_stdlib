---
level: advanced
---

# What a device does without its host

A program that controls a motor or a supply can crash, and its cable can be unplugged. A device whose API declares it
brings such a level to its safe state when the program is lost. The chapter
[When the host goes away](../advanced/lifecycle.md) explains how an API declares this and how a program takes a **hold**
on a level.

`ww_lifecycle` adds the part that people see. `LifecycleInfo` is a trait that any device API can include. It answers
three questions for the whole device: what happened last, who holds which level now, and what each level does when its
program is lost. A person can change the third one, and the device stores the answer.

## Including it in an API

`LifecycleInfo` is a level of its own. The API below has a supply with two channels and a motor that can be held:

```rust
--8<-- "tests/lifecycle_api/src/lib.rs:bench"
```

The trait itself has three properties and two methods:

```rust
--8<-- "ww_lifecycle/src/lib.rs:trait"
```

A path such as `[1, 0]` names a level by the ids of its items from the root, with the index of an array after the id
of the array. A client that has the API description turns it into a name, such as `supply[0]`.

## What happened last

`last_action` is `NothingSinceStart` until a hold ends. After that it holds the event, the level, the name of the
program, and how the action went. A user interface can build a sentence from it: "The supply was switched off: the
program `bench` was lost".

| `Event`     | Meaning                                                                           |
|-------------|-----------------------------------------------------------------------------------|
| `Closed`    | The program ended its hold.                                                       |
| `Lost`      | The program is gone. A device with holds says this for every loss.                |
| `TimeOver`  | An armed level only: no ping came in time.                                        |
| `Stopped`   | An armed level only: a person ended the arming.                                   |
| `Left`      | The program ended its hold and left the outputs as they were.                     |
| `GoingDown` | The device was about to restart, take an update, or lose its power.               |
| `Start`     | The device started, and not every value of its start could be written.            |

The events of an **armed level** come from a device whose levels programs arm through the trait `Arming`
([Arming a level](../advanced/arming.md)). `LifecycleInfo` shows both kinds of levels in the same way. This page says
"hold" for both where they do not differ.

The field `ago` is the age of the action when the value was sent. A device does not send it again as time passes, so an
observer adds the time since it received the value.

`outcome` is `Acting` while the device still runs a step or writes a value, and `Done` afterwards. `Kept` means that
the outputs stayed as they were. `failed` counts the safe values that could not be written.

## Who holds what

`open_holds` lists the levels that are held, with the name of the program and how long the device waits for
its sign of life, the **hold time**. An observer
gets a new list when a hold is taken or ends. A sign of life changes nothing in the list, so it causes no traffic.

For an armed level, `ago` says how long ago the program took it, counted when the value was sent. A device with holds
does not know this, so `ago` is `None` there.

The list never contains the token of a hold or the id of an arming. These prove who the holder is, and no property,
error, log, or debug output of this crate shows them.

## What a person can change

`levels` lists every level that can be held, with the limits of its API and what counts now. `set_level` changes two
things for one level:

- The hold time counts for a program that asks for no time of its own. A time over the level's `time_max` is refused with `TimeOutOfRange`, not shortened.
- What happens without a host is `Stop` or `KeepGoing`. `KeepGoing` is refused with `KeepGoingNotAllowed` unless
  the API declares `keep_going = allowed` for the level.

The shortest hold time is `time_min` of the level's entry. It is `None` when the device has an older version of the
trait.

Three more methods change one of the two and leave the other as it is, so a tool does not have to read the level first:

| Method                    | What it changes                                               | Effect on the protection |
|---------------------------|---------------------------------------------------------------|--------------------------|
| `set_time`                | The hold time, or back to the author's time with `None`       | none                     |
| `stop_without_host`       | The level stops without a host                                | none                     |
| `keep_going_without_host` | The level keeps its outputs without a host, where it is allowed | `unprotect`            |

<figure class="vz-figure" markdown="0">
--8<-- "docs/figures/lifecycle_without_host.svg"
<figcaption>An output of a level whose program is lost. The hold ends one hold time after the last sign of life. Then the output goes to its safe value, or it stays on.</figcaption>
</figure>

`without_host` counts at once, for an open hold too. The hold time counts from the next hold on, and an open hold keeps
the time it was granted.

`set_level`, `keep_going_without_host`, and `reset_levels` have the effect `unprotect`, so a tool asks a person before
it calls them. `reset_levels` forgets every choice.

## Serving it in firmware

`ww_lifecycle_device::HeldLevels` connects the trait with the `Holds` table of the device and with its
[settings store](../basic/settings.md). Load the stored choices before the first server runs, so that they count
for the first hold:

```rust
--8<-- "tests/lifecycle/src/device_tests.rs:load"
```

The read handlers of the level pass each call on. The methods that change a level do the same with the store:

```rust
--8<-- "tests/lifecycle/src/device_tests.rs:handlers"
```

After each request or timer, `poll` says what changed, and the generated `mark_changed_` functions tell the observers:

```rust
--8<-- "tests/lifecycle/src/device_tests.rs:poll"
```

### Levels that programs arm

`ArmedLevels` does the same for a table `Arms`. Turn on the feature `arming` of `ww_lifecycle_device`, and give it the
table that the server gets with `with_arming`:

```rust
static ARMS: Arms<{ api_impl::PLACES }> = Arms::new(&api_impl::ARMING);

let mut held = ArmedLevels::new(&ARMS, Key(2));
```

One call differs. `open_holds` takes the time, because it says how long ago each level was armed:

```rust
--8<-- "tests/lifecycle/src/arming_tests.rs:open_holds"
```

The table counts the changes of both lists together. An observer of `last_action` therefore gets the same value again
when a program arms a level.

A device that moves from holds to arming keeps the stored choices, as long as its levels keep their names.

### Memory and dependencies

The same calls work on a blocking server. `HeldLevels` and `ArmedLevels` allocate nothing. Put yours in a `static` with
the rest of the device's state.

The API crate and the firmware need `ww_stream`, because the properties are observed. A board that reads
`LifecycleInfo` with the embedded client sets `slot_len = 512` in `ww_codegen!`, because the lists have no longest
length that the client can compute.

## What is stored

The choices are one [settings](../basic/settings.md) group, `LifecycleSettings`, on wire line `w1`. Only a level that
differs from its API has an entry. Each entry holds a key, the index in an array, the time, and `without_host`.

The key is a checksum (CRC-32C) of the level's names from the root, such as `supply`. A new firmware can add,
remove, or reorder levels, and each choice still finds its level. The position in a table or an id in the API would
not survive this. A level that gets another name loses its choice and stops without a host, which is the safe side.
Two levels of one API whose names give the same key are a compile error.

An entry can meet an API that has changed. The device then follows these rules, and none of them is an error:

| The API today                               | What the entry does                                             |
|---------------------------------------------|-----------------------------------------------------------------|
| has no such level, or a shorter array       | nothing                                                         |
| no longer allows the level to keep going    | its `KeepGoing` is ignored, and its time counts                 |
| has a `time_max` under the stored time      | its time is ignored, and its `without_host` counts              |

A device stores choices for 8 levels. `set_level` answers `Full` for one more. A later version can raise this number on
the same wire line and still reads what is stored. It can never lower the number.

When the store can't be read, every level stops without a host. The property `levels` then says `Unreadable` in
`stored`, and `set_level` refuses until `reset_levels` clears the store.

## Taking only a part

`last_action` is always there. The open holds are the optional group `holds`, and the choices with their methods are
the group `choices`. A device names the groups that it leaves out in `ww_codegen!`
([Optional items](../api/optional_items.md)). This server shows the last action and the open holds, and lets nobody
change the levels:

```rust
omit = ["lifecycle.choices"],
```

Such a device needs no store. It uses `ShownHolds` instead of `HeldLevels`, and gives it the levels at the start:

```rust
let mut shown = ShownHolds::new(&HOLDS);
shown.set_levels(board.levels());
```

With armed levels, `ShownArms` takes the place of `ShownHolds`.

`ShownHolds` and `HeldLevels` take a `SmallHolds` table too, which leaves out the holder's own values and the detailed
report. What they show stays the same.

To show only the last action, write `omit = ["lifecycle.holds", "lifecycle.choices"]`.

## What it costs

The sizes are for a Cortex-M0+ with one held level, an async server, and `opt-level = "z"` with link-time optimization.
Each row is what the whole firmware image grows by. The first two columns are for a device that already has an observed
property and stored settings. The last two are for a device that has neither, so they include observing and, with the
choices, the settings store:

| What the device shows                      |    Flash | Static memory | Flash, bare device | Static memory, bare device |
|--------------------------------------------|---------:|--------------:|-------------------:|---------------------------:|
| The last action                            |  3,040 B |         232 B |           12,528 B |                      540 B |
| The open holds too                         |  5,444 B |         288 B |           14,684 B |                      596 B |
| The stored choices too, which is all of it | 13,992 B |         944 B |           31,676 B |                    1,692 B |

About half of the last step is the settings group: its record, its codec, and writing it to flash.

Each further level that can be held adds 80 B of memory to `HeldLevels` or `ShownHolds`. `just lifecycle-size` in the
`ww_stdlib` repository measures the images again. A device that doesn't include `LifecycleInfo` pays nothing.
