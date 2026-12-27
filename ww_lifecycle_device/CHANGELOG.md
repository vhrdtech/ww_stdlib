# ww_lifecycle_device changelog

## Unreleased

### Features

- `HeldLevels` serves `LifecycleInfo`, stores the choices as `LifecycleSettings` and applies them to `Holds` (STD-149).
- `ShownHolds` serves the last action and the open holds alone, without a settings store (STD-149).
- `ShownHolds` and `HeldLevels` take a `SmallHolds` table, by a fourth parameter `REPORT` (STD-149).
