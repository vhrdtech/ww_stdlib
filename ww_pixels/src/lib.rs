//! Addressable pixel strip control (STD-142): one strip of WS2812, SK6812 RGBW or similar pixels.
//!
//! [`PixelStrip`] selects an [effect](PixelStrip::effect) that the device runs by itself, so the strip works with no
//! host. A [colour](PixelStrip::colour), a [period](PixelStrip::period) and a perceptual
//! [brightness](PixelStrip::brightness) shape it. All four are settings: a device keeps them across a reboot, and
//! tools see that from `#[effect(edit, persist)]`. A host may also draw the strip itself, frame by frame, through the
//! optional [frame](PixelStrip::frame) sink.
//!
//! Effects in phase: a device with a shared clock (`ww_timebase::Clock`) aligns every periodic effect to period
//! boundaries of shared time, as `ww_indication` does for its animations. A breath of period `P` shows `t mod P` at
//! shared time `t`, so two strips, or the two halves of a split board, breathe together.
//!
//! An effect that only one board has (a keyboard's layer display) lives in that board's own API, next to the
//! strip. While such an effect is on, it takes the strip over, and [`PixelStrip::effect`] keeps the effect the strip
//! returns to.
#![cfg_attr(not(feature = "std"), no_std)]

use ww_api::prelude::*;
use ww_si::prefix::{Centi, Milli};
use ww_si::units::{Ratio, Second};
pub use ww_si::{Count, Fixed, Index, Millis, Range};

ww_si::unit! {
    /// One pixel of a strip: what [`PixelStrip::PIXELS`] counts and [`Frame::first`] indexes.
    pub struct Pixel = "pixel" (long "pixel"), base;
}

/// The most pixels one [`Frame`] carries: 512 bytes of RGBW pixels. A longer strip takes several frames.
pub const FRAME_PIXELS_MAX: usize = 128;

/// How long a strip keeps showing host-drawn frames after the last one before it returns to its effect.
pub const FRAME_HOLD: Millis<u16> = Millis::new(1000);

/// Period of an effect: 100 ms to 60 s in steps of 1 ms, see [`PixelStrip::period`].
pub type Period = Fixed<Second, Milli, u16, Range<100, 60_000>>;

/// Perceptual brightness: 0 % to 100 % in steps of 1 %, see [`PixelStrip::brightness`].
pub type Brightness = Fixed<Ratio, Centi, u8, Range<0, 100>>;

// --8<-- [start:pixel_strip]
/// One strip of addressable pixels: an effect the device runs with its colour, period and brightness, and frames a
/// host draws.
#[ww_trait]
pub trait PixelStrip {
    /// What the strip shows. A device refuses an effect it does not implement with `Unsupported`.
    #[errors(CommonError(Unsupported))]
    #[effect(edit, persist)]
    property!(rw effect: Effect);

    /// Colour of the effects that use one: [`Effect::Solid`], [`Effect::Breath`], [`Effect::Wave`] and
    /// [`Effect::Reactive`].
    #[effect(edit, persist)]
    property!(rw colour: Rgbw);

    /// Period of the periodic effects: one breath, one turn of the rainbow, one pass of the wave, or the fade
    /// after a reactive flash.
    #[effect(edit, persist)]
    property!(rw period: Period);

    /// Perceptual brightness of the whole strip, frames included. The device applies it with a gamma curve, so
    /// 50 % looks half as bright as 100 %. 100 % is the brightest the board allows, which may be below the pixels'
    /// own maximum: a board powered from USB caps it to stay inside its current budget.
    #[effect(edit, persist)]
    property!(rw brightness: Brightness);

    /// Frames drawn by the host. A frame is shown whatever the effect, with the strip's brightness. A device whose
    /// effect is [`Effect::Host`] keeps the last frame; any other effect returns [`FRAME_HOLD`] after the last
    /// frame. Left out by a device without room for a frame buffer.
    #[optional]
    #[effect(actuate)]
    sink!(frame: Frame<'i>);

    /// Number of pixels on the strip, in the order frames address them.
    const PIXELS: Count<Pixel, u16>;

    /// Which colour channels each pixel has.
    const PIXEL_KIND: PixelKind;
}
// --8<-- [end:pixel_strip]

/// What a strip shows, see [`PixelStrip::effect`].
///
/// `Unsized` (default): a later version may add an effect without breaking a host built against this one, which
/// reads it as `Unknown(u32)` (SW-47).
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    ww_repr = nib
)]
pub enum Effect {
    /// Every pixel off.
    Off,
    /// Every pixel in the colour.
    Solid,
    /// The colour fades in and out once per period.
    Breath,
    /// A rainbow moves along the strip, one turn per period; the colour is not used.
    Rainbow,
    /// A band of the colour moves along the strip, one pass per period.
    Wave,
    /// Pixels flash in the colour on an input the board defines (a key press, a sound) and fade over the period.
    Reactive,
    /// Only frames from the host: the strip stays dark until the first frame and keeps the last one.
    Host,
}

/// Which colour channels a pixel has, see [`PixelStrip::PIXEL_KIND`].
///
/// `Unsized` (default), for the same reason as [`Effect`]: room for a new kind of pixel.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    ww_repr = nib
)]
pub enum PixelKind {
    /// Red, green and blue, as on a WS2812. The strip adds an [`Rgbw::w`] to all three channels.
    Rgb,
    /// Red, green, blue and white, as on an SK6812 RGBW.
    Rgbw,
}

/// A colour of red, green and blue. Each component goes from 0 (off) to 255 (full) on a perceptual scale, the
/// scale of [`Brightness`], whatever order the pixel's chip expects them in.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq, Default),
    final_structure
)]
pub struct Rgb {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

/// A colour of red, green, blue and white, on the scale of [`Rgb`].
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq, Default),
    final_structure
)]
pub struct Rgbw {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// White: the white LED of an RGBW pixel, added to all three channels on an RGB pixel.
    pub w: u8,
}

/// Pixels drawn by the host, starting at [`Frame::first`]: see [`PixelStrip::frame`].
///
/// A device shows the strip once a frame reaches its last pixel. A strip longer than [`FRAME_PIXELS_MAX`] is drawn
/// in several frames, the last one ending at the strip's last pixel. Pixels past the end of the strip are left out.
#[derive_shrink_wrap(owned(feature = "std"), derive(Clone, Debug, PartialEq))]
pub struct Frame<'i> {
    /// The first pixel this frame sets.
    pub first: Index<Pixel, u16>,
    /// The colours of the pixels from `first` on.
    pub pixels: FramePixels<'i>,
}

/// The pixels of a [`Frame`], in the strip's [`PixelKind`] or the other one.
///
/// A device converts a frame of the other kind: an [`Rgb`] pixel has no white, and an [`Rgbw`] pixel's white is added
/// to its red, green and blue on an RGB strip.
#[derive_shrink_wrap(owned(feature = "std"), derive(Clone, Debug, PartialEq), ww_repr = nib)]
pub enum FramePixels<'i> {
    /// Three bytes a pixel.
    Rgb(MaxLen<RefVec<'i, Rgb>, FRAME_PIXELS_MAX>),
    /// Four bytes a pixel.
    Rgbw(MaxLen<RefVec<'i, Rgbw>, FRAME_PIXELS_MAX>),
}

impl Rgb {
    /// The colour of these components.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

impl Rgbw {
    /// The colour of these components.
    pub const fn new(r: u8, g: u8, b: u8, w: u8) -> Self {
        Self { r, g, b, w }
    }

    /// The colour an RGB pixel shows for this one: white added to each of red, green and blue, saturating at 255.
    pub const fn to_rgb(self) -> Rgb {
        Rgb {
            r: self.r.saturating_add(self.w),
            g: self.g.saturating_add(self.w),
            b: self.b.saturating_add(self.w),
        }
    }
}

impl From<Rgb> for Rgbw {
    /// The colour with no white.
    fn from(c: Rgb) -> Self {
        Self::new(c.r, c.g, c.b, 0)
    }
}
