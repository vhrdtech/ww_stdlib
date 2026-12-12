---
level: advanced
---

# Block devices and SD cards

A device that holds an SD card, an eMMC chip or a flash chip can let a host read and write its blocks over WireWeaver. Typical uses are loading a file onto the card, checking what a [[recorder]] wrote, and bringing up a card that does not initialise. Two traits cover this. `BlockDevice` of the crate `ww_block` reads and writes blocks of any storage. `SdCard` of the crate `ww_sd` adds raw access to the registers and the commands of an SD card.

The examples come from the tests of the crate `block_sd`. A simulated card with 64 blocks of 512 bytes serves both traits, and a generated [[client]] calls them. Run the tests from a checkout of the `ww_stdlib` repository:

```sh
cargo nextest run -p block_sd
```

## Reading blocks

A block is the smallest unit that the storage reads or writes: 512 bytes on SD cards and eMMC. A **block address** counts blocks from 0. The call `geometry` returns what a host needs to address the storage:

- the block size and the number of blocks;
- the most blocks one call carries;
- the erase unit;
- the product name.

Reads are free. `read`, `crc` and the bulk reads work at any time, even while the device writes to the card itself, because the device serialises the bus. The call `crc` returns the CRC-32 of a range, computed on the device. A host checks what it wrote without reading it back over a slow link.

The test reads two blocks, one call each, and compares the CRC of the device with its own:

```rust
--8<-- "tests/block_sd/src/lib.rs:geometry_read"
```

A host sizes its calls by `max_blocks` of the geometry. A device with 1 KiB messages takes one 512-byte block per call, and a device with 4 KiB messages takes eight. A larger call is refused with `InvalidArgument`, and an address beyond the card with `OutOfRange`.

## Writing under a lease

A write can destroy what the user of the card keeps there. A [[recorder]], for example, logs to the card while the host is connected. Writes therefore need a **lease**. A lease is a token that gives one host the right to write for a limited time. It stops the user of the card for that time.

Without a lease the card is read-only. The test tries to write without one:

```rust
--8<-- "tests/block_sd/src/lib.rs:no_lease"
```

Writing goes like this:

1. Call `claim` with the time in seconds that you need. The device stops the user of the card first, so the call may take a while. Only one lease exists at a time, and a second `claim` fails with `Busy`.
2. Call `write` with the lease, the address, the data and the CRC-32 of the data. The device checks the CRC before it writes anything, and answers `BadCrc` otherwise. Call `erase` to erase a range.
3. Call `release`. The user of the card opens it again and finds what the host wrote.

The figure shows the three calls, and what the user of the card does meanwhile.

<figure class="vz-figure" markdown="0">
--8<-- "docs/figures/block_lease.svg"
<figcaption>A lease stops the user of the card from <code>claim</code> to <code>release</code>; every write renews it.</figcaption>
</figure>

Every call with the lease renews it. When the time passes without a call, or when the card is removed, the lease lapses and the card returns to its user. A host that crashes mid-job therefore leaves the device working again. The test goes through all three calls, including a write with a wrong CRC that changes nothing:

```rust
--8<-- "tests/block_sd/src/lib.rs:lease"
```

The firmware decides which links may take a lease. A USB link may be allowed, for example, and a remote UDP link refused with `Refused`. The [[handler]] of `claim` knows the link from the [handler context](../api/methods.md#handler-context).

## Writing many blocks

Single calls cost a round trip each. The bulk calls `write_runs` and `read_runs` move many runs of blocks over a [credit sink](../nomicon/sink_credit.md) and report how far they got with `written`. The [reference page](ww_block.md#bulk) describes them. A small device leaves them out, like any [optional item](../api/optional_items.md).

## Looking at the SD card itself

The trait `SdCard` is for bring-up and for odd cards. Its calls give the state of the card, its registers as the card sent them, a new initialisation with a report, and single raw commands. The device keeps no parser for the register fields. Your host decodes them.

The test reads the capabilities, the state and the registers of the card:

```rust
--8<-- "tests/block_sd/src/lib.rs:sd_registers"
```

A raw command returns its response, the status bits and the time it took. Commands that only read need no lease. The test reads one block with `CMD17`:

```rust
--8<-- "tests/block_sd/src/lib.rs:sd_command"
```

Commands that change the card, such as an erase, and `reinit` need the lease of `ww_block`, and answer `BadLease` without it. Some commands are restricted. They work only on a build whose capabilities say `unrestricted`. [`ww_sd`](ww_sd.md) lists the commands, the SPI mode and the errors.

## Where to go next

- [Being an I2C or SPI slave](bus_slave.md) is the next chapter.
- [`ww_block`](ww_block.md) and [`ww_sd`](ww_sd.md) list every type, the CRC table sizes and the errors.
- [Recording on the device](ww_recorder.md) is a user of the card that the lease stops.
