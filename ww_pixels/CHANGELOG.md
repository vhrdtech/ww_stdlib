## Unreleased

## [0.2.0] - 2026-12-23

### Changed

- **Breaking:** takes exact_units 0.2.0 (was 0.1.2); the API snapshot's type signatures follow it, same wire.

## [0.1.1] - 2026-12-20

### Fixes

- Takes exact_units 0.1.2 (was 0.1.1); the API snapshot's type signatures follow it, same wire.

## [0.1.0] - 2026-12-13

### Features

- New crate (STD-142): `PixelStrip` with the persisted settings `effect`, `colour`, `period`, `brightness`, an
  `#[optional]` `frame` sink for host-drawn frames, and the consts `PIXELS` and `PIXEL_KIND`. Types `Effect`,
  `PixelKind`, `Rgb`, `Rgbw`, `Frame`, `FramePixels`, `Period`, `Brightness` and the unit `Pixel`.
