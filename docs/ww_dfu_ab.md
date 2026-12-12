---
level: advanced
---

# Updates into two slots

This chapter follows an update on a device whose flash holds two images. The running application receives the plan and
writes the new image into the other slot, so the device keeps working during the whole download. An image that does not
confirm itself is reverted at the next reset. [Firmware update](ww_dfu.md) introduces the traits and the codes that
this chapter uses.

## How the device switches images

The two layouts differ in what makes the new image the running one:

|                        | `2C`, *Swap*                                     | `2R`, *Flip*                                          |
|------------------------|--------------------------------------------------|-------------------------------------------------------|
| What switches          | the bootloader swaps the contents of the slots   | the hardware or boot ROM maps the other bank          |
| The image runs from    | always the same address                          | the same address, whichever bank is mapped there      |
| Cost of the switch     | copying one slot, page by page                   | a reboot, the same for a first boot and for a revert  |
| A power cut during it  | the bootloader continues from its swap state     | the switch is one write, so it happened or it did not |
| Typical parts          | `embassy-boot` on STM32 F1, G0, other one-bank parts | STM32 H7, G4 and L4 bank swap, RP2350, ESP32, nRF dual bank |

In both layouts the bootloader has no link of its own. The application serves `UpdateNode`, `BootControl` and `Stage`,
plus `Inventory` so that a host can plan a delta, plus `StageBulk` for updates on one [[sink]]. `UpdateNode::node`
reports the layout as `Profile::AB` with `SlotSwitch::Copy` or `SlotSwitch::Remap`.

## One call per plan step

Choose one call per [[plan step]] (*Shuttle*) when the link answers within milliseconds, such as USB, Ethernet or a
local network. The update goes like this:

1. The host calls `UpdateNode::node` and reads the layout, the version, the boot state and the [[manifest]] digest. A
   digest that the host knows means that it knows every chunk and can plan a delta. Otherwise it reads
   `Inventory::chunks`.
2. The host reads `Stage::limits`. `max_piece` is the largest piece of a chunk in one call, and `in_flight` is the
   number of calls that may wait for a reply at once.
3. The host calls `Stage::begin(Target::Live, header)`. The device checks everything it can before it writes: the
   format, the flash layout, the security counter, the signature and the boot state.
4. The host sends every plan step with `Stage::erase`, `copy` or `write`. All of them write into the other slot, so
   nothing that the application runs from is touched.
5. The host calls `Stage::finish`. The device checks the new image against its signed descriptor and marks it
   `Staged`.
6. The host calls `BootControl::reboot(BootTarget::App)`. The device switches images and starts the new one on trial.
7. The host connects again. The new image checks what matters to it and calls `BootControl::confirm`. Without a
   confirm, the next reset switches back, and the boot state becomes `Reverted`.

A lost link or a power cut during the download costs only time, because the other slot holds nothing that runs. A plan
step that the device refuses changes nothing and names the reason. The device checks the hash of a `COPY` source before
it copies and the hash of a `WRITE` chunk once all its pieces are in. It checks every index against the slot, and the
whole image in `finish`.

After a lost link, call `begin` with the same header again. The reply has `resumed` set and names the next plan step
in `resume_step`. After a reset during the download, the device has forgotten the session, because the session lives in
RAM, and the host starts over.

## The plan on one sink

Choose one [[sink]] (*Freight*) when a round trip takes long or costs money, such as LoRa, LTE-M, satellite or a gateway
that stores and forwards. A call for each [[plan step]] would cost more time than a delta saves. A host on a fast link
may also choose it to keep the link full.

The host sends the plan on the `plan` [[credit sink]] of `StageBulk`. The device grants credit in bytes as it frees its
buffer, so the host never sends more than fits. A lost segment is sent again from the position that the device
reports.

<figure class="vz-figure" markdown="0">
--8<-- "docs/figures/dfu_freight_credit.svg"
<figcaption>The host sends only as many bytes as the device has granted, and gets one acknowledgement at the end.</figcaption>
</figure>

1. The host calls `UpdateNode::node`, and `Stage::limits` unless it knows the device.
2. The host calls `StageBulk::begin_bulk` with the header, the length of the plan after the header and `ack_every`.
   `None` asks for one acknowledgement at the end.
3. The host opens the `plan` sink and sends the plan in `PlanSegment` pieces. The device applies each plan step as soon
   as its bytes are complete.
4. When all bytes are in, the device sends a `PlanAck` with the status `Complete` on the `plan_ack` [[stream]].
5. `finish`, `reboot` and `confirm` follow as with one call per plan step.

The host of the test begins the session and sends the first half of the plan:

```rust
--8<-- "tests/dfu_scenarios/src/scenarios.rs:bulk"
```

A plan step that fails ends the session with a `PlanAck` whose status is `Failed` with the error. A segment that does
not continue what the device has is answered with the status `Gap` and the position to send from. The device checks the
offset of each segment, then each plan step as `Stage` does.

### Resuming the plan sink

`begin_bulk` with the same header answers with `resumed` set and with `resume_byte`, counted from the end of the header.
The [[sink]] also continues its own session. A host that saved `Sink::cursor()` opens the sink again with
`plan_resume(cursor)`, which answers how many segments the device has. A device that lost the session, for example
through a reset, answers with `StreamError::SinkSessionLost`, and the host starts over. The test restarts its host in
the middle of an update:

```rust
--8<-- "tests/dfu_scenarios/src/scenarios.rs:bulk_resume"
```

[Resuming a credit sink](../nomicon/sink_resume.md) explains the [[cursor]].

## 2C-APP-STEP: Swap Shuttle

This scenario has a copying bootloader and makes one call per [[plan step]], over simulated USB with 64-byte packets.
The host plans a delta from version 1 to version 2 with four `ERASE`, three `COPY` and four `WRITE` plan steps. It sends
one plan step twice, as if the reply was lost, then finishes, reboots and confirms the image. The test is
`swap_shuttle_2c_app_step`.

??? example "The recorded exchange"

    --8<-- "tests/dfu_scenarios/transcripts/2C-APP-STEP.md"

## 2C-APP-BULK: Swap Freight

This scenario has a copying bootloader and sends the plan on one [[sink]], over simulated UDP. The host sends three
segments and restarts. On a new [[connection]] it continues at byte 192 and takes up the session of the sink at its
third segment. It then receives one `Complete`, finishes, reboots and confirms. The test is `swap_freight_2c_app_bulk`.

??? example "The recorded exchange"

    --8<-- "tests/dfu_scenarios/transcripts/2C-APP-BULK.md"

## 2R-APP-STEP: Flip Shuttle

This scenario has a remap and makes one call per [[plan step]], over a simulated WebSocket. It sends a full image of
four `ERASE` and seven `WRITE` plan steps without any `COPY`, so the host needs no [[manifest]]. The reboot, the trial
and the confirm follow. The test is `flip_shuttle_2r_app_step`.

??? example "The recorded exchange"

    --8<-- "tests/dfu_scenarios/transcripts/2R-APP-STEP.md"

## 2R-APP-BULK: Flip Freight

This scenario has a remap and sends the plan on one [[sink]], over simulated USB with 512-byte packets. The host sends a
delta and receives one `Complete`. The new image fails its own checks after the reboot and calls `BootControl::revert`.
The next reset maps version 1 back, and `LastResult` reports `Reverted`. The test is `flip_freight_2r_app_bulk`.

??? example "The recorded exchange"

    --8<-- "tests/dfu_scenarios/transcripts/2R-APP-BULK.md"

## Where to go next

- [Updates in one slot](ww_dfu_one_slot.md) covers devices that cannot hold two images.
- [Reading a transcript](ww_dfu_transcripts.md) explains the notation of the recorded exchanges.
