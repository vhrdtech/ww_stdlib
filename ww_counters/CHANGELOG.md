## Unreleased

## [0.3.0] - 2026-12-23

### Changed

- **Breaking:** takes exact_units 0.2.0 (was 0.1.2); the API snapshot's type signatures follow it, same wire.

## [0.2.1] - 2026-12-20

### Fixes

- Takes exact_units 0.1.2 (was 0.1.1); the API snapshot's type signatures follow it, same wire.

## [0.2.0] - 2026-12-13

### Breaking

- `BUILD_ID_MAX_LEN` is a `Bytes<u16>` (was `usize`): take the number with `.get()`; same wire.
- Feature and module `host` moved to `ww_report::counters_source` (`WwSource`, `CountersDevice`): the API crate no longer pulls `cnt_core`.
- `read_words` is generic over the device's common-error detail type: `Result<_, CommonError<'static, D>>` (STD-139).
- `Counters` has global id 146 instead of 13 (API-20): a rare read whose payload outweighs the id.
- Wire `w2.0` (STD-16): `CountersError` is gone, it held only the common errors: `read`, `reset` and `watch` have no error type, a device refuses with a `CommonError`; `read_words` returns `Result<_, CommonError<'static>>`, `unsupported()` is gone.
- Depends on `ww_api` instead of `wire_weaver` (API-68): the crate no longer pulls the runtime in; `std`/`defmt` forward to `ww_api`.
- `Counters` carries the raw [cnt](https://crates.io/crates/cnt) buffer words, decoded on the host with the firmware's
  ELF (STD-25):
  - `const INFO: CountersInfo` (format version, `ram` / `backup` `BufferInfo { used_words, capacity_words }`,
    `build_id`).
  - `read(buffer: CounterBuffer, offset) -> Result<MaxLen<RefVec<UVlq32>, 64>, CountersError>`.
  - `reset(buffer)`.
  - An optional counted stream `watch(period)` of `CounterChanges`.
  - `len`, `value`, `values`, `values_compressed`, `values_changed`, `metadata`, `kind` and the types `CounterValue`,
    `CountersKind`, `CounterMeta`, `CountersFilter` are gone, and so is the dependency on `ww_log_bare_metal`.
  - Names, types, units and severities are only in the ELF.
  - A device serves `INFO` from a `fn` (`const_model = "INFO=fn"`).
- `CounterValue`, `CountersKind`, `CountersFilter` got `Unknown(u32)` from `derive_shrink_wrap` (SW-47) before
  they were removed.
- `BufferInfo::used_words` and `capacity_words` are `Count<units::Word, u16>` instead of a bare `u16`;
  `Counters::read`'s `offset` and `WordChange::index` are `Index<units::Word, u16 | UNib32>`.
  `host::CountersDevice::read`'s `offset` follows suit. Same bytes on the wire, no wire bump; read the number back
  with `.get()`.

### Features

- `Counters`: items declare what they do with `#[effect(..)]` (API-58).
- `Counters::watch` lists its errors with `#[errors(..)]` (API-32) instead of a hand-written `# Errors` note. Stream
  functions and properties can now carry one. Rustdoc, introspection and the client's warning about an unlisted error
  see it.
- `read_words` and `reset_words` serve `read` / `reset` from a `cnt` buffer (`cnt::counters_ram_buffer()`),
  copying one page into a scratch at once; `BufferInfo::new` for `INFO`.
- Feature `host`: `host::WwSource`, a device's counters as a `cnt_core::Source` over a `CountersDevice` (the two calls
  on a generated client). It has `check` against the ELF (format version, used words). Then `cnt_core` decodes them and
  `cnt_view` shows them (`ww counters`).
- Wire version `w1.0` of its own (EVO-26), in `Cargo.toml` as `[package.metadata.wire_weaver] wire = "w1.0"`. `#[since]` in this crate names its revisions. A Rust-only break of the crate no longer touches the wire line of the APIs using it. The snapshot carries it (`wire`, `ext_wire`), so its hash changed.
