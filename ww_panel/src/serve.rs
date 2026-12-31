//! The trait [`Panels`] and what a device keeps in flash to serve it.

use crate::limits::DESCRIPTION_PIECE;
use crate::live::{ActError, Batch, Event, Revision};
use ww_api::prelude::*;
use ww_si::{Bytes, Index};

ww_si::unit! {
    /// One panel of a module or device.
    pub struct PanelEntry = "panel" (long "panel"), base;
}

// --8<-- [start:panels]
/// The panels of a module or a device.
///
/// A device whose panels bind only to its own API serves [`panel`](Panels::panel) and
/// [`description`](Panels::description) alone.
#[ww_trait]
pub trait Panels {
    /// What each panel is: its id, title, size and hash. A host that knows the hash needs no description.
    property!(ro panel[]: PanelInfo<'i>);

    /// The bytes of one panel, in order, in pieces of at most 128 B. The device closes the stream after the last one.
    /// A host checks the size and the hash of what arrived, and opens the stream again when they differ.
    stream!(description[]: [u8]);

    /// Values of an open panel. Opening the stream opens the panel, and the first batch holds every value; closing the
    /// stream closes it.
    #[optional(live)]
    stream!(changes[]: Batch<'i>);

    /// Tells the module what the person did. It answers at once, also when the work goes on.
    #[optional(live)]
    #[effect(actuate)]
    #[errors(Refused, NotOpen, NoSuchNode)]
    fn act(panel: Index<PanelEntry, u8>, event: Event<'i>) -> Result<(), ActError<'i>>;
}
// --8<-- [end:panels]

/// What a panel is, before its description is read.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq, Eq)
)]
pub struct PanelInfo<'i> {
    /// The id of the panel.
    pub id: &'i str,
    /// Its title.
    pub title: &'i str,
    /// The size of its description.
    pub size: Bytes<u32>,
    /// The hash of its description.
    pub hash: PanelHash,
    /// The revision that its description has now.
    pub revision: Revision,
}

/// The hash of a description: the first 8 bytes of its SHA-256, as WireWeaver hashes an API.
///
/// It finds a description that was read before. It is no proof of where the bytes came from.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    transparent,
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq, Hash)
)]
pub struct PanelHash(pub [u8; 8]);

#[cfg(feature = "hash")]
impl PanelHash {
    /// The hash of the bytes of a description.
    #[must_use]
    pub fn of(description: &[u8]) -> Self {
        use sha2::Digest;
        let digest = sha2::Sha256::digest(description);
        let mut hash = [0; 8];
        for (to, from) in hash.iter_mut().zip(digest.iter()) {
            *to = *from;
        }
        Self(hash)
    }
}

/// A panel as firmware keeps it in flash. `ww_panel_kdl` writes this constant from a text file at build time.
#[derive(Copy, Clone, Debug)]
pub struct StoredPanel {
    /// The id of the panel.
    pub id: &'static str,
    /// Its title.
    pub title: &'static str,
    /// The hash of `bytes`.
    pub hash: PanelHash,
    /// The description.
    pub bytes: &'static [u8],
}

impl StoredPanel {
    /// The answer to [`Panels::panel`], `None` for a description that is larger than any size can say.
    #[must_use]
    pub fn info(&self) -> Option<PanelInfo<'static>> {
        Some(PanelInfo {
            id: self.id,
            title: self.title,
            size: Bytes::new(u32::try_from(self.bytes.len()).ok()?),
            hash: self.hash,
            revision: Revision::new(0),
        })
    }

    /// What [`Panels::description`] sends, piece by piece, straight from flash.
    pub fn pieces(&self) -> impl Iterator<Item = &'static [u8]> + use<> {
        self.bytes.chunks(DESCRIPTION_PIECE)
    }
}
