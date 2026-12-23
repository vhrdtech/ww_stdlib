## Unreleased

## [0.3.0] - 2026-12-23

### Changed

- **Breaking:** takes exact_units 0.2.0 (was 0.1.2); the API snapshot's type signatures follow it, same wire.

## [0.2.1] - 2026-12-20

### Fixes

- Takes exact_units 0.1.2 (was 0.1.1); the API snapshot's type signatures follow it, same wire.

## [0.2.0] - 2026-12-13

### Breaking

- `MAX_NAME_LEN`, `MAX_NOTES_LEN` are `Bytes<u16>` (were `usize`): take the number with `.get()`; same wire.
- `UserInfo` has global id 145 instead of 12 (API-20): a rare read whose payload outweighs the id.
- Wire `w4.0` (STD-16): `UserInfoError` lost its `Common` variant and its lifetime (no `UserInfoErrorOwned`); handlers return `Result<T, wire_weaver::Error<'_, UserInfoError>>`, clients get a common error as `CallError::Common`.
- Depends on `ww_api` instead of `wire_weaver` (API-68): the crate no longer pulls the runtime in; `std`/`defmt` forward to `ww_api`.
- `NameMax` is `Bytes<u8, Range<0, { MAX_NAME_LEN as i64 }>>` (was a `u16`), `NotesMax` `Bytes<u16, Range<0, { MAX_NOTES_LEN as i64 }>>` (EVO-72): the bounds name their consts, and the name cap is in the smallest storage that holds 32. Wire line `w3.0`, as `name_max` is one byte now; never published, the 0.1.0 snapshot saved again in place. `Fixed` and `One` are no longer re-exported (nothing here uses them).
- Reworked (STD-24, never published): `name` is bounded to 32 bytes, `notes` to 256 and `#[optional]`, writes return
  `UserInfoError` (`Common(CommonError)`, `TooLong { max }`). New const item `CAPABILITIES: UserInfoCaps`
  (`name_max`, `notes_max`, `persistent`); a write is saved before the call answers and only when the value changed.
  The crate has `std` and `defmt` features now.

- `UserInfoCaps::name_max` and `notes_max` are `NameMax` / `NotesMax` (`Fixed<units::Byte, One, u16, Range<0, 32>>` /
  `Range<0, 256>>`) instead of a bare `u16`, bounded to what any device can declare; build one with
  `NameMax::bounded(n)` / `NotesMax::bounded(n)`. `UserInfoError::TooLong::max` is `Bytes<u16>` (unbounded: a device's
  own cap). Wire break (new wire line `w2.0`, EVO-60, never published): a bound is part of the contract.

### Features

- `UserInfo`: items declare what they do with `#[effect(..)]` (API-58).
- the `name` and `notes` properties list their errors with `#[errors(..)]` (API-32) instead of a hand-written `#
  Errors` note. Stream functions and properties can now carry one. Rustdoc, introspection and the client's warning
  about an unlisted error see them.
- Page `docs/std_library/ww_user_info.md`, test pair `tests/user_info`.
- Wire version `w1.0` of its own (EVO-26), in `Cargo.toml` as `[package.metadata.wire_weaver] wire = "w1.0"`. `#[since]` in this crate names its revisions. A Rust-only break of the crate no longer touches the wire line of the APIs using it. The snapshot carries it (`wire`, `ext_wire`), so its hash changed.

