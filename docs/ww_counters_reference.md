---
level: advanced
---

# ww_counters reference

`ww_counters` carries a device's `cnt` counters to a host as raw words. This page lists its trait, its types and its
errors. [Counters](ww_counters.md) shows how to serve and read them.

## Trait

`Counters` reads and resets the counter buffers. Its `watch` [[stream]] is optional.

```rust
--8<-- "ww_counters/src/lib.rs:trait"
```

## Types

`CounterBuffer` names a buffer. `CountersInfo` and `BufferInfo` describe the buffers as the linker laid them
out. `CounterChanges` and `WordChange` are what the `watch` [[stream]] sends.

```rust
--8<-- "ww_counters/src/lib.rs:types"
```

## Errors

The trait has no error type of its own. Its [[methods]] return [common errors](../api/errors.md#common-errors):

* `Unsupported` for a buffer or an item that the device lacks;
* `InvalidArgument` for an offset past the used words;
* `Busy` for a `watch` that the device cannot open now.
