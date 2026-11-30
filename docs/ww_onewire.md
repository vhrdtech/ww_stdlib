---
level: basic
---

# ww_onewire

Part of the [IO trait family](io_family.md). `ww_onewire` is a global WireWeaver trait for 1-Wire masters. It resets the bus, finds the
devices on it with a paged or a bit-level search, and runs addressed transactions. A strong pull-up powers
parasite-powered parts. It is `no_std`
by default and depends only on `wire_weaver` and `ww_si` (for the `Second` type `OneWireTransaction::strong_pullup`
uses as a duration).

Add it to a device [[API crate]] with:

```toml
[dependencies]
ww_onewire = "0.1"
```

## The protocol, briefly

A 1-Wire bus is a single data line shared by a master and one or more slaves. Each slave has an 8-byte ROM id
(`RomId`): a family code, a 48-bit serial number, and an 8-bit CRC of the other seven bytes. Every operation starts with
a reset pulse and a presence pulse from any slave listening (`OneWire::reset`); `OneWire::transaction` does this
implicitly. A slave is picked with its `RomId` (`Match ROM`) or, on a bus with one device, skipped entirely
(`rom: None`, `Skip ROM`).

1-Wire has no broadcast that asks who is there, so finding the ROM ids on a bus is a bit-level search. It takes
three steps:

1. a reset;
2. the `Search ROM` command (`0xF0`), written through `OneWire::transaction` with an empty read;
3. up to 64 calls to `OneWire::triplet`, one per ROM bit.

The calls walk a binary tree that branches at every bit position where connected devices disagree.
`OneWire::search` runs this on the device and returns whole ids a page at a time, which is what most hosts want.
`OneWire::triplet` exposes the same primitive to a host that drives the tree walk itself. Such a host can stop early,
for example once it has found the family code it looks for.

## Trait

```rust
#[ww_trait]
pub trait OneWire {
    #[effect(outbound)]
    fn transaction(t: OneWireTransaction<'i>) -> Result<MaxLen<RefVec<'i, u8>, OW_MAX>, OneWireError>;

    #[effect(outbound)]
    fn reset() -> Result<bool, OneWireError>;

    #[effect(outbound)]
    fn search(from: Option<SearchState>, family: Option<FamilyCode>) -> Result<SearchPage<'i>, OneWireError>;

    #[effect(read)]
    fn capabilities() -> OneWireCapabilities<'i>;

    #[effect(edit)]
    fn configure(config: OneWireConfig) -> Result<OneWireConfig, OneWireError>;

    #[effect(outbound)]
    fn triplet(direction: bool) -> Result<Triplet, OneWireError>;
}
```

* `transaction` - the common way to talk to one known device. It resets the bus, selects the ROM (or skips it),
  writes, and reads `read_len` bytes. An optional strong pull-up follows the last byte.
* `reset` - reset pulse on its own; `true` when a device answered with a presence pulse (not an error - an empty
  bus is a normal `false`).
* `search` - paged ROM search: start with `from: None`, continue with each page's `next` until it comes back
  `None`. `family`, when given, only returns ids whose first byte matches it.
* `capabilities` - pins the bus can be put on, IO levels, and whether overdrive / strong pull-up are supported.
* `configure` - puts the bus on one of `capabilities().pins` at a given speed and IO level, or disables it.
  `io_level: None` leaves the level as it is. It answers with what was actually set, as the `configure` of the other
  IO crates does.
* `triplet` - one search step at bit level, for a search run on the host instead of the device (see
  [The protocol, briefly](#the-protocol-briefly)).

## Strong pull-up

Parasite-powered parts have no separate Vcc pin and draw their supply from the data line. During some operations,
such as EEPROM writes and DS18B20 temperature conversions, they need the line actively driven high. The bus pull-up
resistor alone is too weak for that. `OneWireTransaction::strong_pullup` asks the device to do this for the given duration right after
the transaction's last byte; `OneWireCapabilities::strong_pullup` says whether it can.

## Types

* `RomId` - `bytes: [u8; 8]`: family code, 48-bit serial and 8-bit CRC, most to least significant.
* `FamilyCode` - `RomId`'s first byte, `pub u8`: a newtype, exactly its `u8` on the wire (`transparent`).
* `OneWireTransaction<'i>` - `rom: Option<RomId>` (`None` = skip ROM), `write: MaxLen<RefVec<'i, u8>, OW_MAX>`,
  `read_len: Bytes<u16>`, `strong_pullup: Option<Second>`.
* `SearchState` - where a paged `search` left off: `last_rom: RomId` and `last_discrepancy:
  IndexFrom1<RomBit, u8, Range<1, 64>>`. It is the classic Dallas/Maxim search state, carried from one page to the
  next. `RomBit` is a counted [[unit marker]] of this crate, declared with `unit!`.
* `SearchPage<'i>` - `roms: MaxLen<RefVec<'i, RomId>, MAX_ROMS>`, `next: Option<SearchState>` (`None` when all
  devices were found).
* `Triplet` - the result of one `triplet` call: `id_bit`, `cmp_bit` and `direction`. `id_bit` and `cmp_bit` are both
  set when every remaining device agrees on this bit, and both clear at a fork. `direction` is the bit the call
  actually drove onto the bus.
* `OneWireConfig` - `enabled: bool`, `pin: Index<Pin, u8>` (index into `OneWireCapabilities::pins`, `Pin` a counted
  unit marker of `ww_si`), `speed: OneWireSpeed`, `io_level: Option<Volt>`; the argument and the answer of `configure`.
* `OneWireSpeed` - `Standard` / `Overdrive`; `sized`, 1 bit.
* `OneWireCapabilities<'i>` - `pins: MaxLen<RefVec<'i, MaxLen<&'i str, 16>>, MAX_PINS>` (by name), `io_levels:
  MaxLen<RefVec<'i, Volt>, MAX_IO_LEVELS>`, `io_level_min` / `io_level_max: Option<Volt>`, `overdrive: bool`,
  `strong_pullup: bool`.
* `OneWireError` - the [common errors](../api/errors.md#common-errors) beside its own `NoPresence`,
  `CrcMismatch`, `ShortCircuit`; unsized (`unib32` [[discriminant]]), [[evolvable]].

Three Rust constants bound the types:

* `OW_MAX` (256) is the largest write or read of one transaction;
* `MAX_ROMS` (16) is the most ROM ids in one search page;
* `MAX_PINS` (8) is the most pins a bus can be put on.

All enums and structs are behind `#[derive_shrink_wrap]` with `owned(feature = "std")`, so [[owned]] (`*Owned`)
variants are available by enabling the crate's `std` feature (on by default).

## Composing into a device API

A device with one 1-Wire bus implements `OneWire` once, flat, on its API root:

```rust
#[ww_api_root]
pub trait MyAdapter {
    ww_impl!(onewire: ww_onewire::OneWire);
}
```

## Testing (`tests/io_onewire`)

`tests/io_onewire` (with its `tests/io_onewire_api` companion) is a worked, in-process example: a mock bus [[server]]
driven by the generated [[client]] through `tests_common::start_device`. The mock runs the real Dallas/Maxim search
algorithm against a handful of simulated `RomId`s, not canned answers. The test therefore exercises `search`'s
paging, including the `family` filter, and `triplet`'s bit-level walk. A full 64-bit search driven by `triplet`
rebuilds a known `RomId`.
