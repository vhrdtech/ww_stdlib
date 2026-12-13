use ww_api::prelude::*;
use ww_si::prefix::Kibi;
use ww_si::units::BytePerSecond;
use ww_si::{Bytes, Fixed, Mebibytes, Millis, Secs};

use crate::UnknownableBytes;

/// Longest name in the status and card facts (card product name), in bytes.
pub const MAX_NAME: Bytes<u16> = Bytes::new(48);

// --8<-- [start:types]
/// One-use token of a [FormatOffer], see [Recorder::format].
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    transparent
)]
pub struct FormatToken(pub u32);

/// Serial number of the card (CID), see [CardFacts::serial].
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash),
    transparent
)]
pub struct CardSerial(pub u32);

/// The card, see [Recorder::card].
#[derive_shrink_wrap(owned(feature = "std"), derive(Clone, Debug, PartialEq))]
pub struct CardFacts<'i> {
    pub kind: CardKind,
    /// Capacity the card reports.
    pub capacity: Bytes<u64>,
    /// Product name (CID, e.g. `SD64G`), empty if the medium has none.
    pub product: MaxLen<&'i str, { MAX_NAME.get() as usize }>,
    /// Manufacturer id (CID).
    pub manufacturer: u8,
    /// Serial number (CID).
    pub serial: CardSerial,
    /// Allocation unit (SD Status `AU_SIZE`, the larger UHS/video one where given), unknown if the card reports
    /// none: the log then uses 4 MB.
    pub au: UnknownableBytes,
    /// Recording unit of the card's speed class (16 KB and up), unknown if not reported.
    pub recording_unit: UnknownableBytes,
    /// Speed class (SD Status `SPEED_CLASS`), `None` if the card reports none.
    pub speed_class: Option<SpeedClass>,
    /// UHS speed grade (SD Status `UHS_SPEED_GRADE`), `None` if the card reports none.
    pub uhs_grade: Option<UhsGrade>,
    /// Video speed class (SD Status `VIDEO_SPEED_CLASS`), `None` if the card reports none.
    pub video_class: Option<VideoClass>,
    /// What is on the card.
    pub content: CardContent,
    /// Result of the last card check, `None` before one.
    pub check: Option<CardCheck>,
}

/// Speed class of a card, see [CardFacts::speed_class].
///
/// The discriminant of a variant is its number on the card's label.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    self_describing,
    ww_repr = unib32
)]
pub enum SpeedClass {
    /// At least 2 MB/s.
    C2 = 2,
    /// At least 4 MB/s.
    C4 = 4,
    /// At least 6 MB/s.
    C6 = 6,
    /// At least 10 MB/s.
    C10 = 10,
    /// A number this version has no variant for.
    #[future_version]
    Unknown(u8),
}

/// UHS speed grade of a card, see [CardFacts::uhs_grade].
///
/// The discriminant of a variant is its number on the card's label.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    self_describing,
    ww_repr = nib
)]
pub enum UhsGrade {
    /// At least 10 MB/s.
    U1 = 1,
    /// At least 30 MB/s.
    U3 = 3,
    /// A number this version has no variant for.
    #[future_version]
    Unknown(u8),
}

/// Video speed class of a card, see [CardFacts::video_class].
///
/// The discriminant of a variant is its number on the card's label.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    self_describing,
    ww_repr = unib32
)]
pub enum VideoClass {
    /// At least 6 MB/s.
    V6 = 6,
    /// At least 10 MB/s.
    V10 = 10,
    /// At least 30 MB/s.
    V30 = 30,
    /// At least 60 MB/s.
    V60 = 60,
    /// At least 90 MB/s.
    V90 = 90,
    /// A number this version has no variant for.
    #[future_version]
    Unknown(u8),
}

/// Kind of medium, see [CardFacts::kind].
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    ww_repr = nib
)]
pub enum CardKind {
    Sdsc,
    Sdhc,
    Sdxc,
    /// Soldered or socketed eMMC.
    Emmc,
    /// SPI or QSPI NOR flash.
    NorFlash,
}

/// What is on a card, see [CardFacts::content].
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    ww_repr = nib
)]
pub enum CardContent {
    /// Nothing recognised (blank, or a filesystem the device doesn't read).
    Unrecognised,
    /// A volume with files and no ring.
    OtherFiles,
    /// A ring this device mounts.
    Ring,
    /// A ring file that is not where the device put it, see [State::Unbound].
    UnboundRing,
}

/// Result of a card check, see [CardFacts::check]. Rates the card against [Settings] and the data rate configured.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq)
)]
pub struct CardCheck {
    /// Capacity really there: a fake card wraps around when written past its true size.
    pub aliasing_ok: bool,
    /// Sustained sequential write speed.
    pub write_rate: Fixed<BytePerSecond, Kibi, u32>,
    /// Longest single write seen.
    pub worst_stall: Millis<u32>,
    /// Flush size that wrote fastest on this card (0: not measured): the device's default for [Settings::flush].
    pub best_flush: Bytes<u32>,
    pub rating: Rating,
}

/// How the card does against the configured data rate, see [CardCheck::rating].
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    ww_repr = nib
)]
pub enum Rating {
    /// Keeps up with the configured rate with the RAM buffer's margin for its stalls.
    Good,
    /// Keeps up on average, but its worst stall is longer than the buffer holds: drops are possible.
    Marginal,
    /// Slower than the configured rate: drops are certain.
    TooSlow,
    /// Not checked.
    Unchecked,
}

/// What a format starts from, see [Recorder::prepare_format].
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    ww_repr = nib
)]
pub enum FormatAction {
    /// Erase the card: new filesystem, new ring, new read-write region.
    Format,
    /// Create the ring file again after [State::Unbound], keeping the files of the read-write region.
    RecreateRing,
}

/// What a format would do, the answer of [Recorder::prepare_format].
#[derive_shrink_wrap(owned(feature = "std"), derive(Clone, Debug, PartialEq))]
pub struct FormatOffer<'i> {
    /// Pass to [Recorder::format].
    pub token: FormatToken,
    /// How long the token stays valid.
    pub valid_for: Secs<u16>,
    pub action: FormatAction,
    /// The card, with the result of its last check if it had one.
    pub card: CardFacts<'i>,
    /// What the second step erases: the whole card for [FormatAction::Format].
    pub erases: Bytes<u64>,
    /// Whether the card holds a ring with data, and files in its read-write region. A UI warns on these.
    pub has_ring_data: bool,
    pub has_rw_files: bool,
    /// Read-write region size: the default and the limits.
    pub rw_size_default: Mebibytes<u32>,
    pub rw_size_min: Mebibytes<u32>,
    pub rw_size_max: Mebibytes<u32>,
    /// What the ring gets with the default region.
    pub ring: Bytes<u64>,
}
// --8<-- [end:types]

impl SpeedClass {
    /// The class of its number, not of the code in `SPEED_CLASS` (4 there is class 10). `None` for 0, which a card that
    /// reports none has.
    pub const fn from_number(number: u8) -> Option<Self> {
        match number {
            0 => None,
            2 => Some(Self::C2),
            4 => Some(Self::C4),
            6 => Some(Self::C6),
            10 => Some(Self::C10),
            _ => Some(Self::Unknown(number)),
        }
    }

    /// The number of the class, as on the card's label.
    pub const fn number(self) -> u8 {
        match self {
            Self::C2 => 2,
            Self::C4 => 4,
            Self::C6 => 6,
            Self::C10 => 10,
            Self::Unknown(number) => number,
        }
    }
}

impl UhsGrade {
    /// The grade of its number: `None` for 0, which a card that reports none has.
    pub const fn from_number(number: u8) -> Option<Self> {
        match number {
            0 => None,
            1 => Some(Self::U1),
            3 => Some(Self::U3),
            _ => Some(Self::Unknown(number)),
        }
    }

    /// The number of the grade, as on the card's label.
    pub const fn number(self) -> u8 {
        match self {
            Self::U1 => 1,
            Self::U3 => 3,
            Self::Unknown(number) => number,
        }
    }
}

impl VideoClass {
    /// The class of its number: `None` for 0, which a card that reports none has.
    pub const fn from_number(number: u8) -> Option<Self> {
        match number {
            0 => None,
            6 => Some(Self::V6),
            10 => Some(Self::V10),
            30 => Some(Self::V30),
            60 => Some(Self::V60),
            90 => Some(Self::V90),
            _ => Some(Self::Unknown(number)),
        }
    }

    /// The number of the class, as on the card's label.
    pub const fn number(self) -> u8 {
        match self {
            Self::V6 => 6,
            Self::V10 => 10,
            Self::V30 => 30,
            Self::V60 => 60,
            Self::V90 => 90,
            Self::Unknown(number) => number,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every number a card can report survives the enum and the wire, also one without a variant.
    #[test]
    fn grades_keep_every_number() {
        assert_eq!(SpeedClass::from_number(10), Some(SpeedClass::C10));
        assert_eq!(UhsGrade::from_number(3), Some(UhsGrade::U3));
        assert_eq!(VideoClass::from_number(90), Some(VideoClass::V90));
        let mut buf = [0u8; 8];
        for n in 0..=u8::MAX {
            let class = SpeedClass::from_number(n);
            assert_eq!(class.map_or(0, SpeedClass::number), n);
            let video = VideoClass::from_number(n);
            assert_eq!(video.map_or(0, VideoClass::number), n);
            if let (Some(class), Some(video)) = (class, video) {
                let bytes = class.to_ww_bytes(&mut buf).unwrap();
                assert_eq!(SpeedClass::from_ww_bytes(bytes).unwrap(), class);
                let bytes = video.to_ww_bytes(&mut buf).unwrap();
                assert_eq!(VideoClass::from_ww_bytes(bytes).unwrap(), video);
            }
        }
        // `UHS_SPEED_GRADE` has 4 bits
        assert_eq!(UhsGrade::from_number(0), None);
        for n in 1..16 {
            let grade = UhsGrade::from_number(n).unwrap();
            assert_eq!(grade.number(), n);
            let bytes = grade.to_ww_bytes(&mut buf).unwrap();
            assert_eq!(UhsGrade::from_ww_bytes(bytes).unwrap(), grade);
        }
    }
}
