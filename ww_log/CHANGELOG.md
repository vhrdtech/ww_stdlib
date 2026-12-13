## Unreleased

## [0.2.0] - 2026-12-13

### Breaking

- `MAX_TARGET_LEN`, `MAX_MESSAGE_LEN`, `MAX_FRAMES_LEN`, `MAX_BUILD_ID_LEN` are `Bytes<u16>` (were `usize`): take the number with `.get()`; same wire.
- `LogText` has global id 2^30 instead of 14 (API-20): a `GlobalCompact` call to it takes 5.5 bytes for the id.
- Wire `w2.0` (STD-16): `LogError` is gone, it held only the common errors: `level` is `property!(rw level: LevelFilter)`, a device refuses a write with `CommonError::Unsupported`.
- Depends on `ww_api` instead of `wire_weaver` (API-68): the crate no longer pulls the runtime in; `std`/`defmt` forward to `ww_api`.
- Renamed from `ww_log_bare_metal` (STD-26): depend on `ww_log`, `use ww_log::...`. Its global type id 0 goes with
  it (`ww_global::WW_LOG`).
- Reworked for the device contract (STD-26). Same crate version: never published, nothing used it.
    - `LogDefmt`: `stream!(data)`, `property!(ro format)`, `counters()` and `reset_counters()` go. Now `const DEFMT:
      DefmtInfo` (`encoding: DefmtEncoding`, `build_id` of the ELF with the format strings) and `#[stream(DefmtFrames,
      reliable)] fn frames() -> Result<(), LogError>`: whole defmt frames, unit one frame. So `lost` is the exact
      number of dropped log messages. Logs from before the host connects arrive. `DefmtFormat` is renamed
      `DefmtEncoding`, `DefmtCounters` goes (the stream's status counts).
    - `LogText`: `stream!(message)`, `enable_level` / `enabled_levels` and the counters go. Now
      `#[stream(LogRecord, reliable)] fn records()` and `property!(rw level: LevelFilter, LogError)`.
      `Message` becomes `LogRecord` (`severity`, `target` up to 48 bytes, `message` up to 256 bytes, `truncated`),
      timestamps move to the stream head's `t`.
    - `Severity::User` goes, `Severity` is `no_future_version` (`Unknown` goes too).
    - New `LogError` with `#[common] Common(CommonError)`; `ww_si` is no longer a dependency.

### Features

- `LogText`: items declare what they do with `#[effect(..)]` (API-58).
- `LogDefmt::frames`, `LogText::records` and the `LogText::level` property list their errors with `#[errors(..)]`
  (API-32) instead of a hand-written `# Errors` note. Stream functions and properties can now carry one. Rustdoc,
  introspection and the client's warning about an unlisted error see them.
- Wire version `w1.0` of its own (EVO-26), in `Cargo.toml` as `[package.metadata.wire_weaver] wire = "w1.0"`. `#[since]` in this crate names its revisions. A Rust-only break of the crate no longer touches the wire line of the APIs using it. The snapshot carries it (`wire`, `ext_wire`), so its hash changed.
