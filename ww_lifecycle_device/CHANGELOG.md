# ww_lifecycle_device changelog

## Unreleased

### Features

- `HeldLevels` serves `LifecycleInfo`, stores the choices as `LifecycleSettings` and applies them to `Holds` (STD-149).
- `ShownHolds` serves the last action and the open holds alone, without a settings store (STD-149).
- `ShownHolds` and `HeldLevels` take a `SmallHolds` table, by a fourth parameter `REPORT` (STD-149).
- Feature `arming`: `ArmedLevels` and `ShownArms` serve levels that programs arm, with the same stored choices (STD-149).
- `set_time`, `stop_without_host` and `keep_going_without_host` store one part of a choice and leave the other (STD-149).
- Wire `w1.1` costs a Cortex-M0+ 1.8 KB of flash with `choices`, 132 B with open holds alone (STD-149).
