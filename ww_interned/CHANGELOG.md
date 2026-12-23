# Changelog

## [0.1.1] - 2026-12-20

### Fixes

- Takes exact_units 0.1.2 (was 0.1.1); the API snapshot's type signatures follow it, same wire.

## Unreleased

## [0.2.0] - 2026-12-23

### Changed

- **Breaking:** takes exact_units 0.2.0 (was 0.1.2); the API snapshot's type signatures follow it, same wire.

## [0.1.0] - 2026-12-13

### Breaking

- Depends on `ww_api` instead of `wire_weaver` (API-68): the crate no longer pulls the runtime in; `std`/`defmt` forward to `ww_api`.
- `Interned::Id` is `ww_si::Index<InternedStr, UNib32>` instead of a bare `UNib32` (AGENTS.md "Numbers are typed"):
  same byte(s) on the wire, `InternedStr` a counted base of this crate's own declared with `ww_si::unit!`. Depends
  on `ww_si` (`counting`) now.

### Features

- New crate (STD-48): `Interned { Id(UNib32), Text(&str) }` with `Display` (`#17` for an id not resolved).
- Wire version `w1.0` of its own (EVO-26), in `Cargo.toml` as `[package.metadata.wire_weaver] wire = "w1.0"`. `#[since]` in this crate names its revisions. A Rust-only break of the crate no longer touches the wire line of the APIs using it. The snapshot carries it (`wire`, `ext_wire`), so its hash changed.
