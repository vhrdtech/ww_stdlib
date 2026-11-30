---
level: advanced
---

# ww_dfu reference

`ww_dfu` is the set of traits through which a device takes a firmware update. This page lists the traits, their types
and the error. [Firmware update](ww_dfu.md) shows how an update goes, and how to pick a profile for your device.

## Traits

A node that takes part in an update implements some of these five traits. A host reads `UpdateNode::node` first, and
learns from its offers what the node can do.

| Trait         | What it is for                                                       |
|---------------|----------------------------------------------------------------------|
| `UpdateNode`  | Says who the node is and what it offers. Every node implements it.   |
| `BootControl` | Reads the boot state, confirms, reverts and reboots.                 |
| `Inventory`   | Lists the [[image chunks]] that the node holds now.                  |
| `Stage`       | Receives a plan step by step, and applies or stores it.              |
| `StageBulk`   | Receives a whole plan as one stream, for slow and remote links.      |

### `UpdateNode`

```rust
--8<-- "ww_dfu/src/update_node.rs:trait"
```

### `BootControl`

```rust
--8<-- "ww_dfu/src/boot_control.rs:trait"
```

### `Inventory`

```rust
--8<-- "ww_dfu/src/inventory.rs:trait"
```

### `Stage`

```rust
--8<-- "ww_dfu/src/stage.rs:trait"
```

### `StageBulk`

```rust
--8<-- "ww_dfu/src/stage.rs:bulk"
```

## Types

### The node and its offers

```rust
--8<-- "ww_dfu/src/update_node.rs:types"
```

### Boot state

```rust
--8<-- "ww_dfu/src/boot_control.rs:state"
```

```rust
--8<-- "ww_dfu/src/boot_control.rs:target"
```

### Slots and chunks

```rust
--8<-- "ww_dfu/src/inventory.rs:types"
```

### Sessions and plans

```rust
--8<-- "ww_dfu/src/stage.rs:types"
```

## Errors

Every refused [[request]] returns one `Error`. A [[common error]] covers an item that the node does not have.

```rust
--8<-- "ww_dfu/src/error.rs:error"
```
