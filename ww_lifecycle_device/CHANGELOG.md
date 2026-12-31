# ww_lifecycle_device changelog

## Unreleased

### Breaking

- `ArmedLevels` replaces `HeldLevels` and `Chosen`, `ShownArms` replaces `ShownHolds` and `Shown`; `open_holds` takes the time (STD-149).
- Levels are armed: mount `ww_arming::Arming`, use `Arms` for `Holds` or `SmallHolds`; stored choices stay (STD-149).
- The feature `arming` is gone, because armed levels are always there: remove it from `features` (STD-149).

### Features

- `ArmedLevels` serves `LifecycleInfo`, stores the choices as `LifecycleSettings` and applies them to `Arms` (STD-149).
- `ShownArms` serves the last action and the open holds alone, without a settings store (STD-149).
- `set_time`, `stop_without_host` and `keep_going_without_host` store one part of a choice and leave the other (STD-149).
- Wire `w1.1` costs a Cortex-M0+ 1.8 KB of flash with `choices`, 132 B with open holds alone (STD-149).
