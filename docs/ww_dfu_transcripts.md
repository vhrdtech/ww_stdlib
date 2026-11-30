---
level: nomicon
---

# Reading a transcript

Every transcript on the scenario pages ([A/B](ww_dfu_ab.md), [one slot](ww_dfu_one_slot.md)) is recorded by its test and checked against the file the page includes. This page says how to read one and how it stays true.

## Kept in step with the code

A scenario test records the exchange and compares it with `tests/dfu_scenarios/transcripts/<code>.md`:

```rust
--8<-- "tests/dfu_scenarios/src/record.rs:golden"
```

The test fails when the exchange changes, until `just dfu-transcripts` writes the new file and someone looks at the change. The bytes on the scenario pages are therefore the bytes the current code sends.

## Two views

- The **readable view** decodes each `ww_link` message with the API model of the firmware that runs. A [[method]] shows its arguments and result, a [[sink]] write (`⇐`) and a [[stream]] item (`⇒`) their data, and credit and [[sideband]] [[events]] their fields. Each message has its size and first bytes.
- The **wire view** shows every unit of the [[medium]]: USB packets, UDP [[datagrams]] or WebSocket frames.

Both are taken on the device side.

## What is left out

- **Link setup**: `Nop`, `Hello`, `LinkSetup`, `LinkReady` and the WebSocket upgrade. They are the same on every [[connection]] and carry crate versions that change with each release.
- **Pings.**
- **The WebSocket mask**: frames from the host are masked with a random key. They are shown unmasked, with the key zeroed.

## The plan in the transcripts

The [[update plan]] is a small stand-in for chunky's, so the step bytes are readable:

| Part | Bytes |
|---|---|
| header | 35 bytes: magic `WWDP`, format, geometry id, version, step count, length, digest, a toy signature |
| ERASE | `01 block` |
| COPY | `02 dst src hash` |
| WRITE | `03 dst hash len data` |

A hash is SHA-256 truncated to 8 bytes, as in chunky's format 2. [The other side: chunky](ww_dfu_chunky.md) has the real records.
