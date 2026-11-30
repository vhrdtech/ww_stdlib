---
level: basic
---

# ww_indication

`ww_indication` (STD-28) controls the indicators of a device, such as LEDs and buzzers. Every indicator follows one
global mode.

```rust
#[ww_trait]
pub trait Indication {
    #[effect(actuate)]
    property!(rw mode: Mode);
    #[optional]
    #[effect(actuate)]
    property!(rw brightness: Brightness);
    #[optional]
    #[effect(actuate)]
    fn identify(duration: Second);
    #[optional]
    const NAMES: RefVec<'i, &'i str>;
}
```

`mode` is the only item a device must implement: `AllOff`, `OnlyEssential` (only what must stay visible, such as
faults and power) or `Normal`. Everything else is [optional](../api/optional_items.md), each its own item, so a device
picks what its hardware or flash budget supports:

* `brightness` - one `Brightness` setting (`Lowest` .. `Highest`, 5 levels) for every indicator. A device without
  adjustable brightness leaves it out with `omit = ["indication.brightness"]`.
* `identify(duration)` - blinks every indicator for `duration` (a [`ww_si::Second`](ww_si.md)), so that you can find
  the unit on a bench or in a rack, then returns to `mode`. It returns a [`CommonError`](ww_error.md) directly, since
  indication has no error type of its own: `Unsupported` without a way to blink, `Busy` while already identifying.
* `NAMES` - the indicator names in the device's own order, a [`const` item](../api/properties.md#const-items) served
  without a [[handler]]. A device without room to keep them leaves it out.

## Animations in phase (STD-50)

A device with a shared clock aligns every periodic animation to period boundaries of shared time, which is UTC. The
clock is a [`ww_timebase::Clock`](ww_timebase.md#host-sync-std-49), steered by a host or locked to a sync line. A
breath or blink of period `P` shows `t mod P` at shared time `t`, the way WSPR transmissions start on even minutes.

Devices that show the same animation are thus in phase without passing an epoch around, even on different PCs. The
precision is that of the PCs' NTP, plenty for LEDs. A device whose clock runs free starts an animation when its mode
changes. This is a rule for devices, not an API item: there is nothing to call, and a device without a shared clock
implements nothing more. Firmware on embedded_bedrock gets it from `bedrock_led` with `bedrock_sync`.

## Evolution

`Mode` and `Brightness` are `Unsized` (the default). A later version may add a variant, such as an in-between
brightness level or a new mode, without breaking a host built against an older `ww_indication`. That host reads the
new variant as `Unknown(u32)` (SW-47).

`tests/indication` has two mock [[servers]]: one implements only `mode`, the other every optional item.
