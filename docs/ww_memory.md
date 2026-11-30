---
level: advanced
---

# ww_memory

`ww_memory` gives a host low-level access to memory or registers of a device: read and write words at addresses, and
optionally watch addresses for changes. It is `no_std` by default and depends only on `wire_weaver`.

```toml
[dependencies]
ww_memory = "0.1"
```

A card or a flash that a host reads and writes in whole blocks has a different contract. It has geometry and erase
units, a write lease, CRCs and bulk transfers. That contract is [`ww_block`](ww_block.md).

## Traits

| Trait      | Address | Word  | For                                                    |
|------------|---------|-------|--------------------------------------------------------|
| `Memory8`  | `u8`    | `u8`  | Register maps of small chips (I2C/SPI sensors, PMICs). |
| `Memory32` | `u32`   | `u32` | Memory and peripheral registers of a 32-bit MCU.       |

Both traits have the same items. Every read, write and watch of a trait uses the trait's one word type, and an
address counts words of that type.

```rust
--8<-- "ww_memory/src/lib.rs:memory32"
```

* `read` / `read_many` - the word at `addr`, or `len` words from it. With `allow_side_effects` false, the device
  doesn't read an address whose read changes its state, such as a status register cleared on read. `read` then
  answers `CommonError::Refused`, and `read_many` skips the address.
* `write` / `write_many` - the word at `addr`, or consecutive words from it; `CommonError::Refused` for a read-only
  address.
* `watch`, `watching`, `changed` - the [optional](../api/optional_items.md) group `watches`: start watching a word,
  list the watched addresses, and a [[stream]] of `(address, new value)` changes. A device without it writes
  `omit = ["mem.watches"]` (with its own path to the trait), and a host calling them gets `Unimplemented`.
* `address_range` - the first and last valid address.
* `access` - `Access::ReadOnly`, `WriteOnly`, `ReadWrite` or `Custom(Nibble)`.

## Errors

`MemoryError` holds the crate's own variants: `WrongAddress` (outside `address_range`, or a range running past its
end) and `OutOfWatchSlots`. The [common errors](../api/errors.md#common-errors) come beside it. Each [[method]] lists
the variants it returns with `#[errors(..)]`.
