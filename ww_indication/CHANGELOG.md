## Unreleased

## [0.2.0] - 2026-12-23

### Changed

- **Breaking:** takes exact_units 0.2.0 (was 0.1.2); the API snapshot's type signatures follow it, same wire.

## [0.1.1] - 2026-12-20

### Fixes

- Takes exact_units 0.1.2 (was 0.1.1); the API snapshot's type signatures follow it, same wire.

## [0.1.0] - 2026-12-13

### Breaking

- Wire `w2.0` (STD-16): `identify(duration)` returns nothing; a device refuses with a `CommonError` (`#[errors(CommonError(Unsupported, Busy))]`).
- Depends on `ww_api` instead of `wire_weaver` (API-68): the crate no longer pulls the runtime in; `std`/`defmt` forward to `ww_api`.
- Reworked to a lightweight API (STD-28): `mode: Mode` (`AllOff` / `OnlyEssential` / `Normal`) is the only item a
  device must implement. `brightness: Brightness` (5 levels, one setting for all indicators), `identify(duration)`
  (blink everything to find the unit, errors on `CommonError`) and `NAMES` are now `#[optional]`.
- Cut `alert_brightness` / `AlertBrightness`, `animation_enable`, `test_mode` / `TestMode`, and
  `HAS_NOT_CONTROLLABLE`: no replacement, this crate no longer distinguishes alert indicators from informational
  ones, and a per-indicator test mode belongs to a device-specific API.
- `Mode` and `Brightness` are `Unsized` (the default). Both may grow a variant later (an in-between brightness level, a
  new mode). A host built against an older `ww_indication` reads it as `Unknown(u32)` (SW-47) instead of failing. Not
  `no_future_version`, unlike `ww_client_server`'s closed sets.

### Features

- `Indication`: items declare what they do with `#[effect(..)]` (API-58).
- Animations in phase (STD-50). A device with a shared clock (`ww_timebase` host sync or a sync line) aligns its
  periodic animations to period boundaries of shared time (UTC). So devices showing the same animation are in phase
  without an epoch. A rule in the docs of `Indication` and `mode`, no API item. Devices without a shared clock change
  nothing.
- Wire version `w1.0` of its own (EVO-26), in `Cargo.toml` as `[package.metadata.wire_weaver] wire = "w1.0"`. `#[since]` in this crate names its revisions. A Rust-only break of the crate no longer touches the wire line of the APIs using it. The snapshot carries it (`wire`, `ext_wire`), so its hash changed.

### Fixes

- `Indication::identify` was missing its `#[errors(..)]` list (only a hand-written note); it now has
  `#[errors(Unsupported, Busy)]`.
