---
level: basic
---

# ww_pixels

`ww_pixels` (STD-142) controls one strip of addressable pixels, such as WS2812 or SK6812 RGBW LEDs. The device runs
the strip's effect by itself, so the strip works without a host. A host changes the effect and its look, or draws the
strip itself, frame by frame.

```rust
--8<-- "ww_pixels/src/lib.rs:pixel_strip"
```

## Effects and their settings

The `effect` property selects what the strip shows. Four effects use the `colour`: `Solid` shows it on every pixel,
`Breath` fades it in and out, `Wave` moves a band of it along the strip, and `Reactive` flashes it on an input the
board defines, such as a key press. `Rainbow` moves a rainbow along the strip and ignores the colour. `Off` turns
every pixel off, and `Host` shows only the frames a host draws.

The `period` sets how fast a periodic effect runs: one breath, one turn of the rainbow, one pass of the wave, or the
fade after a reactive flash. It is a `Period`, a time from 100 ms to 60 s in steps of 1 ms. A device refuses an effect
that it does not implement with the common error `Unsupported`. For example, a strip without any input refuses
`Reactive`.

The four properties are settings: a device keeps them in flash and starts with them after a reboot. Each one is
marked `#[effect(edit, persist)]`, so tools know that a write survives a reboot and wears the flash. A firmware backs
them with a [[settings group]] in its own API crate and serves them with the `value_on_changed` property model. The
group then writes the flash once a value has settled, as
[Settings that survive a reboot](../basic/settings.md) shows.

## Colour and brightness

A colour is an `Rgbw`: red, green, blue, and white. Each component goes from 0 (off) to 255 (full), in that order,
whatever order the pixel's chip expects. The `PIXEL_KIND` constant says which channels the strip's pixels have. A
`PixelKind::Rgb` strip, such as a WS2812, has no white LED, so it adds the white component to red, green, and blue.
`Rgbw::to_rgb` does that conversion, and `Rgbw::from(Rgb)` makes a colour with no white.

Brightness is perceptual: 50 % looks half as bright as 100 %. The device applies a gamma curve to turn the
brightness and each colour component into a duty cycle. The brightness covers the whole strip, frames included. 100 %
is the brightest the board allows, which may be below what the pixels can do. A board powered from USB, for example,
caps the strip so that all its pixels at full white stay inside the port's current budget.

## Frames from the host

The optional `frame` [[sink]] lets a host draw the strip, for example a daemon that shows the state of a build. Each
`Frame` sets the pixels from `first` on, as `Rgb` or `Rgbw` values. A device converts a frame of the other kind, and
leaves out pixels past the end of the strip. The `PIXELS` constant gives the strip's length.

A frame holds at most `FRAME_PIXELS_MAX` (128) pixels. A longer strip takes several frames, and the device shows the
strip once a frame reaches its last pixel. The sink has no flow control: when the link is full, a frame is lost, and
the next one replaces it.

A frame takes the strip over whatever the effect. With the effect `Host`, the strip stays dark until the first frame
and keeps showing the last one. With any other effect, the strip returns to that effect `FRAME_HOLD` (1 s) after the
last frame. So a host that stops drawing, or crashes, leaves the strip in its usual state. A device without room for
a frame buffer leaves the sink out with `omit = ["strip.frame"]`.

## Effects in phase

A device with a shared clock aligns every periodic effect to period boundaries of shared time, as
[`ww_indication`](ww_indication.md#animations-in-phase-std-50) does for its animations. A breath of period `P` shows
`t mod P` at shared time `t`. So two strips, or the two halves of a split keyboard, breathe in phase without any
message between them.

## Effects of one board

An effect that only one board has belongs in that board's API, next to the strip. A keyboard that lights each layer in
its own colour, for example, adds a layer display and its colours to its own trait. While such an effect is on, it
takes the strip over, and `effect` keeps the effect that the strip returns to. Generic tools still work: they read and
change the strip's own settings, and the board's own items appear beside them.

## Evolution

`Effect`, `PixelKind`, and `FramePixels` are `Unsized` (the default). A later version may add an effect or a kind of
pixel without breaking a host built against an older `ww_pixels`. That host reads the new variant as `Unknown(u32)`
(SW-47). A device drops a frame of a pixel kind it does not know. `Rgb` and `Rgbw` are final structures: a frame
carries three or four bytes per pixel and no length in front of each pixel.

`tests/pixels` has two mock [[servers]]: one implements every item, and the other leaves the frame sink out and serves
the settings as plain fields.
