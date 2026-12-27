# Changelog

## Unreleased

### Breaking

- `Bridge::sets_bit_rates` is now `bit_rates`: a refused switch of the bus goes back to them (CBUS-16).

### Fixes

- A device without `filters` opens; before, the missing item was an error (STD-146).
- A device is known to serve `ww_can_bus` once its introspection data was read, also without a snapshot of its version.
- `ww_can@RATE` opens the only USB device serving `ww_can_bus`; with several, the error names each with its bus name.

### Features

- A bridge is a channel of a redundant bus if its device serves `tx_events` and `tx_abort` (STD-146).
- `list` finds the devices serving `ww_can_bus` with their bus names, opening none (STD-146).
- `ww_can:LABEL@RATE` opens a device by its user label (STD-146).
- First version: a `ww_can_bus` device as a CAN interface of the host's bus, bus name `ww_can` (STD-146).
