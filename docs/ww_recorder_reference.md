---
level: advanced
---

# ww_recorder reference

`ww_recorder` controls a logger that writes tracks to a card or a flash chip. This page lists its traits, its types
and its error. [Recording on the device](ww_recorder.md) and [Tracks and recorder settings](ww_recorder_tracks.md)
show how to use them.

## Traits

### `Recorder`

`Recorder` reads the status and the card, formats the card, starts and stops recordings, and sets how the
[[recorder]] writes.

```rust
--8<-- "ww_recorder/src/lib.rs:recorder"
```

### `Track`

`Track` is one element of the [[recorder]]'s array of tracks, with its settings and counters.

```rust
--8<-- "ww_recorder/src/track.rs:trait"
```

## Types

### Status

```rust
--8<-- "ww_recorder/src/status.rs:types"
```

### Card and format

```rust
--8<-- "ww_recorder/src/card.rs:types"
```

### Recordings and markers

```rust
--8<-- "ww_recorder/src/recording.rs:types"
```

### Settings

```rust
--8<-- "ww_recorder/src/settings.rs:types"
```

### Tracks

```rust
--8<-- "ww_recorder/src/track.rs:types"
```

### Counters

```rust
--8<-- "ww_recorder/src/counters.rs:types"
```

## Errors

```rust
--8<-- "ww_recorder/src/error.rs:error"
```
