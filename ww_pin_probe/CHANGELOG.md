# Changelog

## Unreleased

## [0.8.0] - 2026-12-13

### Breaking

- `board::Connector::span` is an `Option<Span>` with its edges in `Millimeters` (was four plain `f64`).
- `mock` sits behind the new `fakes` feature: tests turn it on through a dev-dependency.
- `Refusal::Common` holds `wire_weaver_client::CommonReply` and `Refusal` is no longer `Eq` (STD-139): a typed detail of the device shows through the reply's `Display`.
- `PinError::Refused` holds a `Refusal` (STD-16): `Refusal::Common(CommonErrorOwned)` for a held point, `Refusal::PinDiag(PinDiagErrorOwned)` for the API's own.

### Features

- New crate (TOOL-15, host side of STD-47): pin tests on any device serving `ww_pin_diag::PinDiag`, wherever in its
  API.
  - `probe::run` tests pulls (external pull-up, pull-down, floating, held), shorts to GND and to the supply per point,
    and shorts between points. It tests only with what each point's caps allow, reports refusals, and calls
    `release_all` at the end, also when cancelled or failed.
  - `select::select` (names, `P<n>` ids, ranges, globs on names and groups).
  - `plan::Plan` (expectations, narrower `allow`, `[shorts] among` / `same_net`) and `plan::save` (writes what a board
    shows into `expect`, keeping the file's comments).
  - `device::DevicePins` (`Pins` over a `DynClient`, `PinDiag` found by introspection) and `device::Names`.
  - `mock::MockBoard` for tests.
  - Names sent as ids show as `#<id>` until the ELF lookup lands (STD-48).
- Live view of every point (TOOL-21, what `ww pins tui` runs):
  - `board::Board` reads a board preset. That is boardmap's board description as it is (`[board] name`/`geometry`,
    `[[view.connector]]`, `[aliases]`, `[pins]` roles), or a preset for ww alone with `nets` and `columns` per
    connector. Pads, positions and nets of a boardmap description come from its geometry JSON, with nets joined across
    fitted `SB*` solder bridges.
  - `Board::point_for` matches points to pads by net, joined net or alias. `Board::columns` gives board order.
  - `live::Layout` (connectors in board order, points on no pad apart, or a panel per group).
  - `live::Cursor` stepping across panel edges.
  - `live::Live` (`read_all`, `command` with `Command::{Input, Drive, Toggle, Weak, ReadAll, Release}`, `release`,
    refusals as messages).
  - `bank::BankPins`: `Pins` over every `ww_gpio::Bank` of a device (arrays entered by valid indices), modes and pulls
    put back by `release_all`.

### Fixes

- Builds its bank and pin clients on `ResourceIndex` paths (STD-115, `wire_weaver_client`'s breaking change).
- `probe::Setup::new` with no selected points takes the plan's points also when there are watched ones; it took none, so `--plan F --watch X` tested only X (TOOL-15).
