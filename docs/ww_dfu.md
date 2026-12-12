---
level: advanced
---

# Firmware update

A device in the field needs new firmware without a [[debug probe]]. `ww_dfu` is the standard API for this: a handful of
traits that a device puts into its API. Any host that knows them can then update it over any link. This
chapter explains what an update carries, which traits a device serves, and which of eight arrangements fits your flash
and your link. The two chapters after it follow each arrangement through to the end.

The examples come from the tests of the crate `dfu_scenarios`. A [[simulated device]] with simulated flash runs next to
the host, over a simulated USB, UDP or WebSocket link. Run the update that this chapter shows from a checkout of the
`ww_stdlib` repository:

```console
$ cargo nextest run -p dfu_scenarios swap_shuttle_2c_app_step
```

## What an update carries

An update is an [[update plan]]: a header and a list of [[plan steps]]. The plan steps turn what the device
holds into the new [[firmware image]]. The header names the image that the plan produces and the flash layout that it
was made for, and it is signed. A plan step is one of three operations:

| Plan step | What the device does          | What travels over the link |
|-----------|-------------------------------|----------------------------|
| `ERASE`   | erases one erase block        | the block number           |
| `COPY`    | copies a chunk it already has | two chunk numbers, a hash  |
| `WRITE`   | writes a chunk of new data    | the data and its hash      |

A [[chunk|image chunk]] is the unit of an image that a plan step reads or writes. All chunks of an image have the same
size. A **delta** plan contains `COPY` plan steps: code that did not change is moved or kept, not sent again. A **full
image** is a plan made only of `ERASE` and `WRITE` plan steps.

A device that does not do deltas serves the same traits and never sees a `COPY`. A host sends a full image when it does
not know what the device holds, for example with a development build. It also sends one when a delta would not be
smaller.

The plan, the [[manifest]] (the list of chunks the device holds) and the descriptor of the image are records of the
chunky protocol. [`chunky_mcu_updater`](https://github.com/romixlab/chunky_mcu_updater) defines them byte by byte in its
[`SPEC.md`](https://github.com/romixlab/chunky_mcu_updater/blob/main/SPEC.md) (a draft) and implements them in
[`chunky_format`](https://github.com/romixlab/chunky_mcu_updater/blob/main/chunky_format/src/lib.rs). `ww_dfu` only
carries these records, as raw bytes. The same repository has the code of a real application and host, which
[The other side: chunky](ww_dfu_chunky.md) describes. [`ww dfu flash`](cli_dfu.md#ww-dfu-flash) updates such a device in
one command.

## Where the new image goes

How a device switches to a new image depends on its flash. The figure shows the four layouts that `ww_dfu` covers,
each named by a code and a nickname.

<figure class="vz-figure" markdown="0">
--8<-- "docs/figures/dfu_slots.svg"
<figcaption>Where the update is written, and what makes it the running image, in each of the four layouts.</figcaption>
</figure>

A **slot** is a part of flash that holds one image. With two slots (an A/B layout), the running application writes the
new image into the other slot. An image that does not confirm itself is reverted. With one slot, there is no way back
once the old image is overwritten.

An **updater** is a program that receives updates while the application does not run. It is a bootloader with its own
link, or a small write-protected recovery application.

## The traits

A device picks from five traits, according to its role in an update:

| Trait         | What it is for                                                               | Served by                       |
|---------------|------------------------------------------------------------------------------|---------------------------------|
| `UpdateNode`  | says who the device is, its versions and state, and which other traits exist | every device                    |
| `BootControl` | boot state, confirm, revert, reboot into the application or the updater      | every device                    |
| `Inventory`   | lists the chunks the device holds, which the host plans a delta against      | the program that gets the plan  |
| `Stage`       | receives a plan one plan step at a time, finishes or aborts the session      | the program that gets the plan  |
| `StageBulk`   | receives a whole plan on one sink, with one acknowledgement at the end       | the same, on a slow link        |

The application of a device with two slots serves all five. This is the whole API of the simulated one:

```rust
--8<-- "tests/dfu_app_api/src/lib.rs:api"
```

An application that an updater updates serves only the first two, and the updater serves all five:

```rust
--8<-- "tests/dfu_lean_app_api/src/lib.rs:api"
```

A host always starts with `UpdateNode::node`. One call tells it the flash layout, the versions, the boot state, a
digest of the [[manifest]] and which traits are there. On a slow link, this is often the only call before the update.

## One update, from start to finish

This is the simplest case: two slots on a fast link. The figure shows the calls in order, and the state of the device
beside them. The code of the test follows it.

<figure class="vz-figure" markdown="0">
--8<-- "docs/figures/dfu_update_sequence.svg"
<figcaption>An update of a device with two slots. The new image runs on trial until the host confirms it.</figcaption>
</figure>

The host connects and asks the device who it is. Then it asks `Stage` for its limits, such as the largest piece of a
[[chunk|image chunk]] that one call can carry:

```rust
--8<-- "tests/dfu_scenarios/src/scenarios.rs:ask"
```

The host then opens an [[update session]] by sending the plan header, which the device checks before it writes anything.
Next, the host sends every [[plan step]]. `finish` checks the finished image against its signed descriptor, and `reboot`
restarts the device:

```rust
--8<-- "tests/dfu_scenarios/src/scenarios.rs:send"
```

The `send_steps!` macro of the test calls `Stage::erase`, `copy` or `write` for each plan step. The test sends plan
step 5 twice, as a host does after a lost reply. The device recognises a plan step it already has and skips it.

After the reset, the new image runs **on trial**. The host connects to the same device again and confirms the image:

```rust
--8<-- "tests/dfu_scenarios/src/scenarios.rs:confirm"
```

Without `confirm`, the next reset switches back to the previous image. The
[recorded exchange](ww_dfu_ab.md#2c-app-step-swap-shuttle) shows every message of this update, down to the USB
packets.

## The scenarios

Each arrangement has a code, `<slots><switch>-<receiver>-<delivery>`, and a two-word nickname:

- **Slots and switch**: `2C` two slots, the bootloader copies the new image into place. `2R` two slots, the hardware
  remaps the boot address. `1S` one slot, the plan is stored and applied later. `1L` one slot, applied live.
- **Receiver**: `APP` the running application receives the plan; `UPD` an updater does.
- **Delivery**: `STEP` one call per [[plan step]], through `Stage`. `BULK` the whole plan on one [[sink]], through
  `StageBulk`.
- **Nickname**: the layout (*Swap*, *Flip*, *Parcel*, *Pit stop*) and the delivery. *Shuttle* goes back and forth for
  every plan step; *Freight* sends one load and gets one receipt.

| Code                                                           | Nickname         | Flash                  | Receives | Downtime           | Revert |
|----------------------------------------------------------------|------------------|------------------------|----------|--------------------|--------|
| [2C-APP-STEP](ww_dfu_ab.md#2c-app-step-swap-shuttle)           | Swap Shuttle     | two slots, copy        | app      | one slot copy      | yes    |
| [2C-APP-BULK](ww_dfu_ab.md#2c-app-bulk-swap-freight)           | Swap Freight     | two slots, copy        | app      | one slot copy      | yes    |
| [2R-APP-STEP](ww_dfu_ab.md#2r-app-step-flip-shuttle)           | Flip Shuttle     | two slots, remap       | app      | a reboot           | yes    |
| [2R-APP-BULK](ww_dfu_ab.md#2r-app-bulk-flip-freight)           | Flip Freight     | two slots, remap       | app      | a reboot           | yes    |
| [1S-APP-STEP](ww_dfu_one_slot.md#1s-app-step-parcel-shuttle)   | Parcel Shuttle   | one slot and plan area | app      | applying the plan  | no     |
| [1S-APP-BULK](ww_dfu_one_slot.md#1s-app-bulk-parcel-freight)   | Parcel Freight   | one slot and plan area | app      | applying the plan  | no     |
| [1L-UPD-STEP](ww_dfu_one_slot.md#1l-upd-step-pit-stop-shuttle) | Pit-stop Shuttle | one slot               | updater  | download and apply | no     |
| [1L-UPD-BULK](ww_dfu_one_slot.md#1l-upd-bulk-pit-stop-freight) | Pit-stop Freight | one slot               | updater  | download and apply | no     |

The bootloader needs a link of its own only in the two *Pit stop* scenarios, unless a recovery application takes its
place. A full image works in all eight scenarios.

The other combinations have no code, because another one is always better:

- **Two slots with a stored plan**: the second slot already is the place for the update. Storing a plan to apply it in
  place later costs a plan area and gives up the revert. Such a device answers `Unsupported`, and
  `StageLimits::stored` is false.
- **Two slots received by an updater**: the application can write the second slot while it runs. Rebooting into an
  updater would only add downtime and a second link.
- **One slot, applied live, received by the application**: the application would overwrite the code it runs from. An
  application that copies itself to RAM to do this is an updater.
- **One slot, stored, received by an updater**: an updater with a link can apply the plan live. It resumes after a
  power cut just as well, so storing first only costs the plan area.

## Picking yours

1. **Does the flash hold two images?**
    - Yes, and the chip or its boot ROM can map either one to the boot address: choose **2R**. Examples are the bank
      swap of STM32 H7, G4 and L4, RP2350 partition tables, ESP32 OTA partitions and nRF dual bank.
    - Yes, but the image always runs from the same address (single-bank parts with `embassy-boot`, STM32 F1 and G0):
      choose **2C**.
    - No: continue with question 2.
2. **Must the device work during the download, or has the bootloader no link?** For example, a download over LoRa can
   take hours. A bootloader of 8 kilobytes has no room for USB.
    - Yes, and the flash has a plan area as large as the largest plan: choose **1S**.
    - No, and the bootloader or a recovery application has a link: choose **1L**.
3. **How long is a round trip?**
    - Short (USB, Ethernet, a local network, RTT): choose `STEP`. Errors name the [[plan step]] that failed, and up
      to `StageLimits::in_flight` calls can wait for their replies at once.
    - Long or metered (LoRa, LTE-M, satellite, a gateway that stores and forwards): choose `BULK`. The plan flows on
      a [[credit sink]], never more than the device has room for.

## What every scenario shares

- **The device trusts nothing it receives.** It checks every index and offset against its own layout before it touches
  flash (`OutOfRange`). A `COPY` source and a `WRITE` [[chunk|image chunk]] must match the hash in their [[plan step]]
  (`SourceMismatch`, `HashMismatch`). The plan header must match the device's layout, lowest allowed security counter
  and release signature before the first plan step (`WrongGeometry`, `BelowFloor`, `BadSignature`). The finished image
  must match the signed descriptor before the device stages it (`VerifyFailed`). The hash of one chunk is not a trust
  boundary; the signed descriptor of the whole image is.
- **A junk plan never costs a signature check.** Chunky's device code first checks the fields that need no
  cryptography. These are magic, format, signature scheme, reserved bytes and image length. Only then does it verify the
  signature.
- **The plan header identifies a session.** Sent again with `begin` or `begin_bulk`, the header of an unfinished
  session resumes it. The reply has `resumed` set and says where to continue.
- **Plan steps have an order.** The device refuses a plan step ahead of its turn with `OutOfOrder` and names the plan
  step it expects. It accepts a plan step it already has and skips it, so sending one again is always harmless.
- **A reboot ends the [[connection]].** `BootControl::reboot` replies before the reset. The host then connects to the
  same device again, by its USB serial number or IP address, and talks to whichever program answers. When that is a boot
  ROM that does not speak WireWeaver, see [Following a reboot](../advanced/follow_reboot.md).

## Where to go next

- [Updates into two slots](ww_dfu_ab.md) covers *Swap* and *Flip*, one [[plan step]] per call and on one [[sink]].
- [Updates in one slot](ww_dfu_one_slot.md) covers *Parcel* and *Pit stop*.
- [Inside ww_dfu](ww_dfu_internals.md) shows the [[simulated device]] behind the transcripts;
  [Reading a transcript](ww_dfu_transcripts.md) says how they are made and checked.
- [ww_dfu reference](ww_dfu_reference.md) lists the traits, their types and the error.
