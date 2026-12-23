## Unreleased

## [0.3.0] - 2026-12-23

### Changed

- **Breaking:** takes exact_units 0.2.0 (was 0.1.2); the API snapshot's type signatures follow it, same wire.

## [0.2.1] - 2026-12-20

### Fixes

- Takes exact_units 0.1.2 (was 0.1.1); the API snapshot's type signatures follow it, same wire.

## [0.2.0] - 2026-12-13

### Breaking

- `MAX_NAME_LEN` is a `Bytes<u16>` (was `usize`): take the number with `.get()`; same wire.
- `PwmCapabilities::duty_bits` is `duty_resolution`; same wire.
- Wire `w2.0` (STD-16): `PwmError` lost its `Common` variant and its lifetime (no `PwmErrorOwned`); handlers return `Result<T, wire_weaver::Error<'_, PwmError>>`, clients get a common error as `CallError::Common`.
- Depends on `ww_api` instead of `wire_weaver` (API-68): the crate no longer pulls the runtime in; `std`/`defmt` forward to `ww_api`.
- `PwmChannel::set_duty`, `PwmOutput::duty`, `PwmActual::duty` and `CaptureValue::DutyCycle` are `Duty16`
  (`exact_units`' "0..=65535 = 0..100 %" alias) instead of a bare `u16` (AGENTS.md "Numbers are typed").
  `PwmCapabilities::duty_bits` is `Fixed<Bit, One, u8>` (kept its name: the `Duty16` fields already read as "duty").
  `PwmChannelInfo::group` is a new `TimerGroup(u8)` newtype instead of a bare `u8`. Wire-compatible (`Duty16` and
  `Fixed` are exactly their `u16` / `u8` on the wire, and `TimerGroup` is `transparent`).

- `PwmError<'i>`: the first variant is `#[common] Common(CommonError<'i>)` (STD-16): `Unsupported`, `InvalidArgument`,
  `InUse`, `Busy`, `WrongState`, `NoPower`, `Refused`, `Timeout` come from `ww_error::CommonError`; `SharedTimer` stays.
  It is no longer `self_describing` (newer variants read as `Unknown(n)`), carries a lifetime (`PwmErrorOwned` on
  hosts), has `Display` from its doc lines, and every method lists its variants with `#[errors(..)]`. Devices return
  `CommonError::Unsupported.into()` (or `?` a helper returning `CommonError`).

### Features

- `PwmChannel`, `PwmCaptureChannel`: items declare what they do with `#[effect(..)]` (API-58).
- `PwmCaptureChannel::capture` lists its errors with `#[errors(..)]` (API-32) instead of a hand-written `# Errors`
  note. Stream functions and properties can now carry one. Rustdoc, introspection and the client's warning about an
  unlisted error see it.
- New crate (STD-19): `Pwm` with `channel[]: PwmChannel` (`set_output`, `set_duty`, `stop`, `state`), `PwmCapture`
  with `channel[]: PwmCaptureChannel` (frequency, duty, pulse width, edge count; `capture(config)` is a
  counted stream function, API-31, `set_capture` / `read_capture` poll without a stream). Full rustdoc on every trait and
  type (`# Errors` sections per method), `cfg_attr_borrowed(feature = "defmt", derive(defmt::Format))` on every
  type, mock server and in-process tests (`tests/io_pwm` + `tests/io_pwm_api`), docs page
  (`docs/std_library/ww_pwm.md`).
- Wire version `w1.0` of its own (EVO-26), in `Cargo.toml` as `[package.metadata.wire_weaver] wire = "w1.0"`. `#[since]` in this crate names its revisions. A Rust-only break of the crate no longer touches the wire line of the APIs using it. The snapshot carries it (`wire`, `ext_wire`), so its hash changed.
