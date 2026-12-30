# ww_lifecycle changelog

## Unreleased

### Features

- `LifecycleInfo`: last action, open holds, and the hold time and `WithoutHost` a person chose per level (STD-149).
- The groups `holds` and `choices` are optional: a small device leaves them out with `omit` (STD-149).
- Wire `w1.1`: `OpenHold::ago`, `LevelChoice::time_min`, and the events `TimeOver` and `Stopped` of armed levels (STD-149).
- `set_time`, `stop_without_host`, `keep_going_without_host` change one part of a choice; a server with `choices` implements them (STD-149).
