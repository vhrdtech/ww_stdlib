---
level: nomicon
---

# The other side: chunky

`ww_dfu` is the [[transport]] half of an update. What it carries, and the code that checks and applies it on the device, is [chunky](https://github.com/romixlab/chunky_mcu_updater) (`chunky_mcu_updater`, public).

## The records

[`SPEC.md`](https://github.com/romixlab/chunky_mcu_updater/blob/main/SPEC.md) is the protocol in octets (a draft): the records, the receiver's checks in order, delivery modes, resume and segmentation, with annotated vectors. Its section 10 describes this carrier.

[`chunky_format/src/lib.rs`](https://github.com/romixlab/chunky_mcu_updater/blob/main/chunky_format/src/lib.rs) defines the records. They are `shrink_wrap` types with a fixed little endian layout. Rust reads the same bytes, with or without `BufReader`, and so does a generated C reader.

| Record | Magic | What it holds |
|---|---|---|
| Descriptor | `CKY2` | A 64-byte body (product, version, security counter, image length, geometry, SHA-256 of the image) and a 64-byte seal over a domain string and exactly the body's bytes. The scheme is Ed25519, or SHA-256 only for an unsigned build, which a signed device refuses. |
| Plan | `CKP2` | A 145-byte header (geometry, step count, body length, the descriptor), then the steps. A step is a `head_tail` enum read through `Step::view`: `ERASE` is 3 bytes, `COPY` 13, `WRITE` 13 plus one chunk. |
| Manifest | `CKM2` | A 13-byte header and one entry per chunk: a hash (8 bytes of SHA-256), blank or unreadable. |

## What carries them

The raw octets are these records:

- `Stage::begin` and `StageBulk::begin_bulk` take the 145 header bytes.
- `Stage::write` carries one step's data.
- The `StageBulk::plan` [[sink]] carries the body as segments.

What a node answers with `Error::BadSignature`, `BelowFloor`, `WrongGeometry` or `VerifyFailed` is what chunky decides. `WrongGeometry` is what chunky and the spec call `GeometryMismatch`.

## The code around it

| Crate | What it is |
|---|---|
| [`chunky/src/apply.rs`](https://github.com/romixlab/chunky_mcu_updater/blob/main/chunky/src/apply.rs) | The apply engine. It runs an untrusted plan against the DFU slot over `embedded_storage`, one step per call: the descriptor first, then every `COPY` source and `WRITE` hash, then the whole image. |
| [`chunky_ww`](https://github.com/romixlab/chunky_mcu_updater/blob/main/chunky_ww/src/lib.rs) | The real device side of this API (scenario `2C-APP-STEP`, `no_std`). `ChunkyNode` answers `UpdateNode`, `BootControl`, `Inventory` and `Stage` with the apply engine and a boot backend (embassy-boot swap, hardware bank swap), so a firmware's generated handlers only forward. |
| [`chunky_ww_host`](https://github.com/romixlab/chunky_mcu_updater/blob/main/chunky_ww_host/src/lib.rs) | The host side: node, manifest, plan, steps pipelined up to `StageLimits::in_flight` (`PreparedCall::send`), timeouts from the flash layout, reboot into the trial, the device's confirm or revert. [`ww dfu flash`](cli_dfu.md#ww-dfu-flash) is built on it. Its end-to-end tests run it against `chunky_ww` on chunky's simulated flash over the simulated USB of `in_process`. |

`chunky_ww` has one error without a variant in `ww_dfu`: `Error::Custom(1)` (`chunky_ww::CUSTOM_NOT_BLANK`). The chunk a `COPY` or `WRITE` goes to is not blank and nothing was written. The host reads the [[manifest]] again and plans again (section 10 of `SPEC.md`).

## Status

Chunky does not implement the `ww_dfu` traits yet (chunky NET-1 is open). It is the device core and the record format that `ww_dfu` carries. The [[server]] side that exposes them as `UpdateNode`, `Stage` and the rest is to come. Until then the exchanges on the scenario pages are recorded with the stand-in plan.
