---
level: advanced
---

# What a device does without its host

A program that controls a motor or a supply can crash, and its cable can be unplugged. A device whose API declares it
brings such a level to its safe state when the program is lost. The chapter
[When the host goes away](../advanced/lifecycle.md) explains how an API declares this. A program then **arms** a level,
which tells the device that the program is in charge of it ([Arming a level](../advanced/arming.md)).

`ww_lifecycle` adds the part that people see. `LifecycleInfo` is a trait that any device API can include. It answers
three questions for the whole device: what happened last, which program has which level now, and what each level does
when its program is lost. A person can change the third one, and the device stores the answer.

## Including it in an API

`LifecycleInfo` is a level of its own. The API below has a supply with two channels and a motor that programs arm:

```rust
--8<-- "tests/lifecycle_api/src/lib.rs:bench"
```

Each of these levels mounts the trait `Arming`, here for one output of the supply:

```rust
--8<-- "tests/lifecycle_api/src/lib.rs:supply"
```

`LifecycleInfo` has three properties and five methods:

```rust
--8<-- "ww_lifecycle/src/lib.rs:trait"
```

A path such as `[1, 0]` names a level by the ids of its items from the root, with the index of an array after the id
of the array. A client that has the API description turns it into a name, such as `supply[0]`.

## What happened last

`last_action` is `NothingSinceStart` until an arming ends. After that it holds the event, the level, the name of the
program, and how the action went. A user interface can build a sentence from it: "The supply was switched off: the
program `bench` was lost".

| `Event`     | Meaning                                                                           |
|-------------|-----------------------------------------------------------------------------------|
| `Closed`    | The program ended its arming.                                                     |
| `Lost`      | The hub or the client library said that the program is gone.                      |
| `TimeOver`  | No ping came in time.                                                             |
| `Stopped`   | A person ended the arming.                                                        |
| `Left`      | The program ended its arming and left the outputs as they were.                   |
| `GoingDown` | The device was about to restart, take an update, or lose its power.               |
| `Start`     | The device started, and not every value of its start could be written.            |

Firmware built on `ww_lifecycle_device` 0.1.1 or older can use holds, an earlier way for a program to be in charge of a
level. Such a device shows a hold as it would show an arming. It says `Lost` for every loss, so a tool that reads older
devices expects `Lost` where this table has `TimeOver` or `Stopped`.

The field `ago` is the age of the action when the value was sent. A device does not send it again as time passes, so an
observer adds the time since it received the value.

`outcome` is `Acting` while the device still runs a step or writes a value, and `Done` afterwards. `Kept` means that
the outputs stayed as they were. `failed` counts the safe values that could not be written.

## Who has what

`open_holds` lists the armed levels, with the name of the program and how long the device waits for its ping, the
**hold time**. An observer gets a new list when a level is armed or its arming ends. A ping changes nothing in the list,
so it causes no traffic.

The field `ago` says how long ago the program armed the level, counted when the value was sent. It is `None` from a
device that uses holds, because such a device does not know it.

The list never contains the id of an arming. The id proves which program has the level, and no property, error, log, or
debug output of this crate shows it.

## What a person can change

`levels` lists every level that can be armed, with the limits of its API and what counts now. `set_level` changes two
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
<figcaption>An output of a level whose program is lost. The arming ends one hold time after the last ping. Then the output goes to its safe value, or it stays on.</figcaption>
</figure>

`without_host` counts at once, also for a level that is armed. The hold time counts from the next arming on, and a level
that is armed keeps the time it was granted.

`set_level`, `keep_going_without_host`, and `reset_levels` have the effect `unprotect`, so a tool asks a person before
it calls them. `reset_levels` forgets every choice.

## Serving it in firmware

`ww_lifecycle_device::ArmedLevels` connects the trait with the table `Arms` of the device and with its
[settings store](../basic/settings.md). Give it the table that the server gets with `with_arming`:

```rust
static ARMS: Arms<{ api_impl::PLACES }> = Arms::new(&api_impl::ARMING);

let mut held = ArmedLevels::new(&ARMS, Key(2));
```

Load the stored choices before the first server runs, so that they count for the first arming:

```rust
--8<-- "tests/lifecycle/src/device_tests.rs:load"
```

The read handlers of the level pass each call on. Two of them also pass the time, because their answers contain ages. The
methods that change a level do the same with the store:

```rust
--8<-- "tests/lifecycle/src/device_tests.rs:handlers"
```

After each request or timer, `poll` says what changed, and the generated `mark_changed_` functions tell the observers:

```rust
--8<-- "tests/lifecycle/src/device_tests.rs:poll"
```

### Moving a firmware from holds

A device that moves from holds to arming keeps the stored choices, as long as its levels keep their names. In the
firmware, `ArmedLevels` replaces `HeldLevels`, and `ShownArms` replaces `ShownHolds`. `open_holds` takes the time now,
as `last_action` does. The table `Arms` has no room for values of the program, so it also replaces `SmallHolds`.

### Memory and dependencies

The same calls work on a blocking server. `ArmedLevels` allocates nothing. Put it in a `static` with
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

Such a device needs no store. It uses `ShownArms` instead of `ArmedLevels`, and gives it the levels at the start:

```rust
let mut shown = ShownArms::new(&ARMS);
shown.set_levels(board.levels());
```

To show only the last action, write `omit = ["lifecycle.holds", "lifecycle.choices"]`.

## What it costs

The sizes are for a Cortex-M0+ with one armed level, an async server, and `opt-level = "z"` with link-time optimization.
Each row is what the whole firmware image grows by. The first two columns are for a device that already has an observed
property and stored settings. The last two are for a device that has neither, so they include observing and, with the
choices, the settings store:

| What the device shows                      |    Flash | Static memory | Flash, bare device | Static memory, bare device |
|--------------------------------------------|---------:|--------------:|-------------------:|---------------------------:|
| The last action                            |  3,188 B |         232 B |           12,888 B |                      540 B |
| The open holds too                         |  5,700 B |         288 B |           14,820 B |                      596 B |
| The stored choices too, which is all of it | 15,476 B |         944 B |           33,248 B |                    1,692 B |

About half of the last step is the settings group: its record, its codec, and writing it to flash.

Each further level that can be armed adds 80 B of memory to `ArmedLevels` or `ShownArms`. `just lifecycle-size` in the
`ww_stdlib` repository measures the images again. A device that doesn't include `LifecycleInfo` pays nothing.
