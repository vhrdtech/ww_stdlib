---
level: advanced
---

# Updates in one slot

This chapter follows an update on a device that holds only one image. The application is rewritten in place, so there is
no way back once the old image is overwritten. Two arrangements do this: the application stores the plan and the
bootloader applies it later, or an updater applies the plan while it arrives. [Firmware update](ww_dfu.md) introduces
the traits and the codes that this chapter uses.

## Stored plan or live plan

|                          | `1S`, *Parcel*                                     | `1L`, *Pit stop*                                        |
|--------------------------|----------------------------------------------------|---------------------------------------------------------|
| Who receives the plan    | the running application                            | an updater                                              |
| Where the plan goes      | a plan area in flash, then the bootloader applies it | straight into the application slot                    |
| Extra flash              | a plan area as large as the largest plan           | none                                                    |
| Link of the bootloader   | none                                               | needed, unless a recovery application has one           |
| Downtime                 | the time to apply the plan                         | from the reboot into the updater until the new image    |
| A power cut while applying | the bootloader continues from its apply journal  | the updater starts again, and the host continues        |

Choose `1S` when the application must keep working during a long download. Choose `1L` when the flash has no room for a
plan area; it is also the fastest from start to end. Neither arrangement can revert. A `1L` device reports
`Profile::InPlace`, and so does a `1S` device; the host says which one it wants with the `Target` of `begin`.

## Storing the plan, then applying it

The bootloader of a `1S` device has no link. It applies a stored plan on its own and keeps an [[apply journal]]: one bit
for each [[plan step]], which it clears without an erase. The application serves `UpdateNode`, `BootControl`,
`Inventory` and `Stage`, plus `StageBulk` for updates on one [[sink]]. `Stage::limits` reports `stored` as true and the
size of the plan area.

1. The host calls `UpdateNode::node`. It reads `Inventory::layout` and `Inventory::chunks` when it does not know the
   [[manifest]] digest, as with a development build or after an interrupted update.
2. The host reads `Stage::limits` and calls `Stage::begin(Target::Stored, header)`. A plan that does not fit the plan
   area is refused with `PlanTooBig`.
3. The host sends the plan steps. The device stores them in the plan area in the plan's byte form, and the application
   slot does not change.
4. The host calls `Stage::finish`. The device checks the stored plan **before anything is touched**. The plan must be
   complete, and the header must carry a valid signature. Every `COPY` source and every `WRITE` chunk must match its
   hash. The state becomes `PlanStored`.
5. The host calls `BootControl::reboot(BootTarget::App)`. The bootloader applies the plan, checks the new image
   against its descriptor and starts it. There is no trial: `LastResult` reports `Confirmed`.

<figure class="vz-figure" markdown="0">
--8<-- "docs/figures/dfu_stored_plan.svg"
<figcaption>The application only fills the plan area. The bootloader rewrites the application slot after the reset and records each finished plan step in its journal.</figcaption>
</figure>

On one sink, the host calls `StageBulk::begin_bulk(Target::Stored, ..)` and sends the plan on the `plan`
[[credit sink]]. The bytes after the header are the content of the plan area, unchanged. The application answers other
calls in the meantime. With `ack_every`, it reports its position every so many bytes during a very long download.

A power cut during the download loses nothing that the device has stored. After the reset, `begin` or `begin_bulk` with
the same header continues where the plan area ends. During the apply, the bootloader writes each finished plan step into
its journal. After a power cut, it does the plan step in progress again and goes on. The host sees only a longer reboot.

A plan that fails while the bootloader applies it leaves the application slot unbootable. The device then reports
`Outcome::Recovery` and needs an updater, so keep a way to recover for this case.

## Applying the plan while it arrives

The updater of a `1L` device is the bootloader with its own link, such as USB or CAN. It can also be a small
write-protected recovery application at its own address. `NodeInfo::role` says which of the two it is (`Bootloader` or
`Recovery`); the flow is the same. The updater must come back up after any power cut and finish the job. It therefore
keeps the session header and the next [[plan step]] in flash.

The application only needs `UpdateNode` and `BootControl`, often only to reboot into the updater. The updater serves
`UpdateNode`, `BootControl`, `Inventory` and `Stage`, plus `StageBulk` for updates on one [[sink]].

1. The host calls `UpdateNode::node` on the application. Its `offers` have no `stage`, so the host reboots into the
   updater with `BootControl::reboot(BootTarget::Updater)`.
2. The host connects to the same device again. A different program with a different API answers.
3. The host calls `UpdateNode::node` and `Stage::limits`. An updater usually has a small buffer, so chunks arrive in
   pieces of `max_piece`.
4. The host calls `Stage::begin(Target::Live, header)`. From here until the session finishes, the application slot does
   not boot, and the state is `Updating`.
5. The updater applies each plan step as it arrives. The planner of the host never copies from a chunk that an earlier
   plan step has overwritten.
6. The host calls `Stage::finish`. The updater checks the new image against its descriptor and marks it bootable.
7. The host calls `BootControl::reboot(BootTarget::App)`, and the new application runs.

<figure class="vz-figure" markdown="0">
--8<-- "docs/figures/dfu_live_plan.svg"
<figcaption>From <code>begin</code> until <code>finish</code>, only the updater can run on the device.</figcaption>
</figure>

The test shows how the host gets from the application to the updater:

```rust
--8<-- "tests/dfu_scenarios/src/scenarios.rs:to_updater"
```

On one sink, the host calls `StageBulk::begin_bulk(Target::Live, ..)` and sends the plan in segments of at most
`max_piece`. The updater parses the plan steps from the segments and applies each one as soon as it is complete.

### Resuming after a power cut

A power cut leaves no bootable application. The bootloader sees that and starts the updater again, which reports the
state `Updating` and no application. The host calls `begin` with the same header and continues at `resume_step`. The
[[plan step]] that was in progress is done again from its first piece:

```rust
--8<-- "tests/dfu_scenarios/src/scenarios.rs:resume"
```

On a [[sink]], `begin_bulk` answers with the byte after the last applied plan step. The host sends the bytes of an
incomplete plan step again. A plan step that fails ends the session with the status `Failed`, and the device stays in
the updater until a session finishes.

## What the device checks

In both arrangements, the device checks the following:

- the header (format, layout, lowest security counter and signature), before it changes anything;
- every index against the slot;
- the hash of every `COPY` source and of every `WRITE` chunk;
- the finished image against its descriptor.

A `1S` device checks the `COPY` and `WRITE` hashes twice: as the [[plan steps]] arrive and again in `finish`,
before it applies anything.

## 1S-APP-STEP: Parcel Shuttle

This scenario stores the plan and makes one call per [[plan step]], over simulated USB with 64-byte packets. The host
does not know the [[manifest]] and reads it with `layout` and `chunks`. It stores a plan of ten plan steps, one of which
copies from a block that is not erased yet. It reboots, and the power fails while the bootloader applies plan step 5.
The journal resumes, and version 2 boots.

The test is `parcel_shuttle_1s_app_step`.

??? example "The recorded exchange"

    --8<-- "tests/dfu_scenarios/transcripts/1S-APP-STEP.md"

## 1S-APP-BULK: Parcel Freight

This scenario stores the plan and sends it on one [[sink]], over simulated UDP. The application answers `node` in the
middle of the download, still as version 1 in the state `Confirmed`. The rest of the plan follows, then one `Complete`,
`finish` into `PlanStored`, the reboot and the apply. The test is `parcel_freight_1s_app_bulk`.

??? example "The recorded exchange"

    --8<-- "tests/dfu_scenarios/transcripts/1S-APP-BULK.md"

## 1L-UPD-STEP: Pit-stop Shuttle

This scenario applies the plan live and makes one call per [[plan step]], over simulated USB with 64-byte packets. The
application reboots into the updater, which takes chunks in pieces of 32 bytes. The power fails halfway through plan
step 7, the device comes back in the updater, and `begin` continues at plan step 7. The test is
`pit_stop_shuttle_1l_upd_step`.

??? example "The recorded exchange"

    --8<-- "tests/dfu_scenarios/transcripts/1L-UPD-STEP.md"

## 1L-UPD-BULK: Pit-stop Freight

This scenario applies the plan live and sends it on one [[sink]], over a simulated WebSocket. The application reboots
into the updater, and the plan goes in segments of 32 bytes. One `Complete` and `finish` into `Confirmed` follow, and
the new application starts. The test is `pit_stop_freight_1l_upd_bulk`.

??? example "The recorded exchange"

    --8<-- "tests/dfu_scenarios/transcripts/1L-UPD-BULK.md"

## Where to go next

- [Updates into two slots](ww_dfu_ab.md) covers devices that can hold two images.
- [Reading a transcript](ww_dfu_transcripts.md) explains the notation of the recorded exchanges.
- [Recording on the device](ww_recorder.md) is the next chapter.
