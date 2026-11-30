---
level: advanced
---

# ww_block

`ww_block` (STD-39) serves a **block device** over WireWeaver: a storage medium that a host reads, checks, writes and erases in whole blocks by their LBA. An SD card, eMMC, and NOR or NAND flash are block devices. The crate is a thin layer over the driver that a firmware has anyway, and it lets a host do almost everything else:

* read a live card with a PC tool, as if the card were in a card reader;
* lay out a filesystem on the PC and write it out;
* image a card over the link;
* test a card with writes, CRCs and timings.

It is `no_std` by default and depends on `wire_weaver` and `ww_error`.

```toml
[dependencies]
ww_block = "0.1"
```

Raw SD commands and the card's registers are [`ww_sd`](ww_sd.md), served next to `ww_block` for the same card. Register access by word, with flags for side effects and with watches, is [`ww_memory`](ww_memory.md). A block device has a different contract: geometry and erase units, permission to write, CRCs and bulk transfers. So the two are separate crates.

```rust
pub const MAX_TRANSFER: usize = 4096;

#[ww_trait]
pub trait BlockDevice {
    #[effect(read)]
    fn geometry() -> Result<Geometry<'i>, BlockError<'i>>;
    #[effect(read)]
    fn read(lba: Index<Block, u64>, count: Count<Block, u16>) -> Result<MaxLen<RefVec<'i, u8>, MAX_TRANSFER>, BlockError<'i>>;
    #[effect(read)]
    fn crc(lba: Index<Block, u64>, count: Count<Block, u32>) -> Result<u32, BlockError<'i>>;

    #[effect(edit)]
    fn claim(lease: Secs<u16>) -> Result<Lease, BlockError<'i>>;
    #[effect(edit)]
    fn release(lease: Lease) -> Result<(), BlockError<'i>>;
    #[effect(persist)]
    fn write(lease: Lease, lba: Index<Block, u64>, data: MaxLen<RefVec<'i, u8>, MAX_TRANSFER>, crc: u32)
        -> Result<(), BlockError<'i>>;
    #[effect(persist, destructive)]
    fn erase(lease: Lease, lba: Index<Block, u64>, count: Count<Block, u32>) -> Result<(), BlockError<'i>>;

    #[optional(bulk)]
    #[credit]
    #[effect(persist)]
    sink!(write_runs: WriteRun<'i>);
    #[optional(bulk)]
    #[counted]
    stream!(written: RunAck);
    #[optional(bulk)]
    #[stream(ReadRun<'i>, counted)]
    fn read_runs(lba: Index<Block, u64>, count: Count<Block, u64>) -> Result<(), BlockError<'i>>;
}
```

The LBA, block counts and sizes are typed numbers of `ww_si`: `Index<Block, u64>`, `Count<Block, T>` and `Bytes<T>`. The unit is in the type, not in the field name, and the bytes are those of the plain integers they replace. A **lease** is the host's permission to write, described [below](#writes-need-a-lease). Its type `Lease`, a newtype of `u32`, is also a dependency of `ww_sd`, for the commands of `ww_sd` that need the same lease.

## Geometry

`geometry()` answers the `Geometry` of the storage medium, or `NoMedium` without a card:

| Field | Meaning |
|---|---|
| `kind` | `SdCard`, `Emmc`, `NorFlash`, `NandFlash`, `Other` |
| `block_size`, `block_count` | bytes per block (512 for SD and eMMC) and blocks on the medium |
| `max_blocks` | most blocks one `read`, `write` or bulk run carries on this device, at most `MAX_TRANSFER` bytes: what fits its message size and buffers |
| `erase_blocks` | blocks in an erase unit: the SD card's allocation unit (AU), a NOR flash's sector |
| `best_write_blocks` | the write size that measured fastest, if measured |
| `erased` | what erased blocks read as: `Zeros`, `Ones` or `Unspecified` |
| `erase_before_write` | NOR flash: a block must be erased before it is written again |
| `read_only` | write-protected: `claim` answers `ReadOnly` |
| `medium_id` | a `MediumId`, changes when another medium is inserted, so a host notices a swap between calls |
| `name` | product name (the card's CID, a flash's part), may be empty |

A host sizes its calls by `max_blocks`. A device with messages of 1 KiB takes one block of 512 bytes per call. A device with messages and buffers of 4 KiB takes eight.

## Reads are free

`read`, `crc` and the bulk `read_runs` work at any time, also while the device writes the card itself, since the device serializes the bus. `crc(lba, count)` is the CRC-32 of a range, computed on the device. A host thus checks what it wrote without reading it back over a slow link.

The CRC is CRC-32/ISO-HDLC, the one of zip and Ethernet. `ww_block::crc32` and `crc32_update` compute it on either side. An STM32 CRC unit gives the same result with reflected input and output.

### CRC-32 table size

`crc32` and `crc32_update` compute with `CRC32_ISO_HDLC` of `ww_crc`, the CRC that the UDP framing of `ww_link` uses too. A firmware with both crates therefore links one table. A cargo feature of `ww_crc` picks the size of that table. All three choices give identical CRC-32/ISO-HDLC results. The tests of `ww_crc` and `ww_block` check them against a reference table at every length and split.

| Feature | Table | Flash (the table itself) | Notes |
|---|---|---|---|
| *(none, default)* | bitwise, no table | 0 B | smallest, slowest: what a device with little flash to spare uses |
| `table-256` | 256 entries | 1 024 B | measured on an RP2350 (rePort 027): bitwise `crc32_update` runs about 2.9 ms per 8 KiB; enabling this table raised the device's end-to-end `crc` throughput from 1.36 MB/s to 2.6-3.0 MB/s |
| `table-slice16` | 16 lanes of 256 entries | 16 384 B | fastest, not yet measured on real hardware: its cycles need `DWT CYCCNT` on silicon |

With both features on, the faster `table-slice16` wins instead of a build error. `cargo clippy --all-features` and `cargo doc --all-features` therefore still build. The `std` feature of `ww_block` turns on `table-slice16` for hosts. A firmware picks one in its own `Cargo.toml`, for example:

```toml
ww_crc = { version = "0.5", features = ["table-256"] }
```

## Writes need a lease

A write can destroy what the card's own user keeps there, such as a [[recorder]] that logs to the card. A host therefore writes only under a lease:

1. `claim(lease)` first stops the card's user, so that a recorder syncs and closes its log. Then it returns the lease, a `Lease`, which may take a while. Only one lease exists at a time, and `claim` answers `CommonError::Busy` while another is held.
2. `write(lease, lba, data, crc)` writes whole blocks, and `erase(lease, lba, count)` erases a range. The erase is `CMD38` on an SD card, a sector erase on flash, or a discard on eMMC. `write` checks `crc`, the CRC-32 of `data`, before it writes anything, and answers `BadCrc` on a mismatch. It answers once the blocks are on the storage medium.
3. `release(lease)` gives the card back. Its user opens the card again and finds what the host wrote.

Every call that carries the lease renews it. The lease lapses after the seconds given to `claim` pass without such a call, or when the card is removed. The card then goes back to its user, and a call with the old lease answers `BadLease`. A host that crashed in the middle of a job thus leaves a working device after that time.

The host cannot write beside a running user, for example outside the area that a recorder uses. A PC that wants to change files on a live card uses the card's USB mass storage view instead, when the device has one.

### Who may write

The firmware decides per link who may take the lease. For example, USB and RTT may, and a remote UDP link may not. A link without that right gets `CommonError::Refused` from `claim`, and without a lease it writes nothing. `ww_block` has no access rules of its own. The firmware's [[handler]] of `claim` learns which link a [[request]] came on from `cx.medium()`; see [Methods](../api/methods.md#handler-context).

## Bulk

The optional group `bulk` is for long jobs and slow links, such as writing a prepared filesystem or imaging a card. A device without it leaves it out with `omit = ["card.bulk"]`, the path from your API root (see [Optional items](../api/optional_items.md)). A host that calls it then gets `Unimplemented`.

- `write_runs` is a [credit sink](../nomicon/sink_credit.md) of `WriteRun { lease, lba, crc, data }`, so the host never sends more than the device has room for. The device writes each run as `write` would. The outcome comes on `written` as `RunAck { lba, count, status }`, in the order of the runs. `RunStatus` is `Written`, or the reason the run was not written: `BadLength`, `OutOfRange`, `BadLease`, `BadCrc`, `WriteFailed` or `NoMedium`. `written` is a [[counted stream]] whose unit is a run, so a host learns about lost acknowledgements and checks those ranges with `crc`.
- `read_runs(lba, count)` opens a counted stream of `ReadRun { lba, data }`, whose unit is a block. It carries the whole range at the full speed of the link, instead of one call per run. Opening it again starts another range.

To prepare a card on the PC, a host for example calls `geometry()` and lays out the filesystem. Then it calls `claim`, sends the sectors over `write_runs`, checks a `crc` per region, and calls `release`. The device needs no formatting code for that.

## Errors

`BlockError` nests `CommonError` first (see [ww_error](ww_error.md)), then its own variants. Each call lists those it returns (`#[errors]`):

| Variant | When |
|---|---|
| `NoMedium` | no card in the slot, or the medium doesn't answer |
| `OutOfRange` | a block past the last one |
| `BadLease` | the lease lapsed, was released, or is not the current one |
| `BadCrc` | `write`'s CRC doesn't match the data: nothing was written |
| `ReadOnly` | the medium is write-protected |
| `ReadFailed { reason }`, `WriteFailed { reason }` | the medium reported an error |
| `CommonError::Busy` | another lease is held (`claim`), or the bus is taken |
| `CommonError::Refused` | this link may not write the card (`claim`) |
| `CommonError::InvalidArgument` | more than `max_blocks`, or `data` that isn't whole blocks |

## Serving it

`ww api scaffold <crate>` prints the [[server]] struct and every [[handler]] stub. The struct includes the `SinkCredit` of `write_runs` and the `Counted` states of the [[streams]]. `tests/block_sd` serves a mock card as a block device and as an SD card. It also serves a small read-only flash that leaves `bulk` out.
