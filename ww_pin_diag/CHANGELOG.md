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

- Wire `w2.0` (STD-16): `PinDiagError` lost its `Common` variant; handlers return `Result<T, wire_weaver::Error<'_, PinDiagError<'_>>>`, clients get `InUse` as `CallError::Common`.
- Depends on `ww_api` instead of `wire_weaver` (API-68): the crate no longer pulls the runtime in; `std`/`defmt` forward to `ww_api`.
- `PinDiag::set` and `read`'s `point` is `Index<TestPoint, u16>` (new counted marker of this crate, not named `Point`:
  that is the struct describing one entry of `POINTS`) instead of a bare `u16` (AGENTS.md "Numbers are typed").
  Wire-compatible (`Index` is exactly its `u16` on the wire).

### Features

- `PinDiag`: items declare what they do with `#[effect(..)]` (API-58).
- `PinDiag` is `#[claim(exclusive)]` (SRV-34): a client can claim pin diagnostics through the hub. Wire compatible, only the introspection data changes.
- New crate (STD-47): `PinDiag` trait (`POINTS`, `set`, `read`, `release_all`), `Point`, `PointCaps`, `PointState`, `Drive`, `PinDiagError`. Page `docs/std_library/ww_pin_diag.md`, test pair `tests/pin_diag`.
- Wire version `w1.0` of its own (EVO-26), in `Cargo.toml` as `[package.metadata.wire_weaver] wire = "w1.0"`. `#[since]` in this crate names its revisions. A Rust-only break of the crate no longer touches the wire line of the APIs using it. The snapshot carries it (`wire`, `ext_wire`), so its hash changed.
