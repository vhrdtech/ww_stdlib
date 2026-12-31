//! The limits of panels: a named constant each, and [`Limit`] to check a number against one.

use crate::live::{PicturePixel, TableRow};
use crate::serve::PanelEntry;
use crate::types::{GridColumn, GridRow, PanelNode, PanelUnitEntry, PanelUse, Points};
use ww_si::{Bytes, Count, Millis};

ww_si::unit! {
    /// One menu entry of a module.
    pub struct MenuEntry = "entry" (long "entry" plural "entries"), base;
    /// One level of nodes.
    pub struct Level = "level" (long "level"), base;
    /// One condition of a node.
    pub struct ConditionEntry = "condition" (long "condition"), base;
    /// One value of a choice.
    pub struct OptionEntry = "option" (long "option"), base;
    /// One column of a table.
    pub struct TableColumn = "column" (long "column"), base;
    /// One value or cell in a batch.
    pub struct BatchValue = "value" (long "value"), base;
    /// One batch of changes.
    pub struct BatchEntry = "batch" (long "batch" plural "batches"), base;
    /// One picture of a canvas.
    pub struct Picture = "picture" (long "picture"), base;
    /// One open copy of a panel.
    pub struct OpenCopy = "copy" (long "copy" plural "copies"), base;
}

/// Bytes in one piece of a description, see [`Panels::description`](crate::Panels::description).
pub const DESCRIPTION_PIECE: usize = 128;
/// Panels of one module or device.
pub const PANELS_MAX: Count<PanelEntry, u8> = Count::new(16);
/// Menu entries of one module.
pub const MENU_ENTRIES_MAX: Count<MenuEntry, u8> = Count::new(32);
/// The description of a panel from a program.
pub const PROGRAM_DESCRIPTION_MAX: Bytes<u32> = Bytes::new(64 * 1024);
/// The description of a panel from a device.
pub const DEVICE_DESCRIPTION_MAX: Bytes<u32> = Bytes::new(8 * 1024);
/// Nodes of a panel.
pub const NODES_MAX: Count<PanelNode, u16> = Count::new(512);
/// Levels of nodes: a node at the top is on the first.
pub const DEPTH_MAX: Count<Level, u8> = Count::new(6);
/// Columns of a grid.
pub const GRID_COLUMNS_MAX: Count<GridColumn, u8> = Count::new(24);
/// Rows of a grid.
pub const GRID_ROWS_MAX: Count<GridRow, u16> = Count::new(512);
/// Columns or rows that one node covers.
pub const GRID_SPAN_MAX: Count<GridRow, u16> = Count::new(24);
/// Width and height of a free area.
pub const FREE_SIDE_MAX: Points = Points::new(4_096);
/// Entries that a panel uses, its device items included.
pub const USES_MAX: Count<PanelUse, u16> = Count::new(255);
/// Units of a panel.
pub const UNITS_MAX: Count<PanelUnitEntry, u8> = Count::new(64);
/// Conditions of a node.
pub const CONDITIONS_MAX: Count<ConditionEntry, u8> = Count::new(8);
/// Values of a choice.
pub const OPTIONS_MAX: Count<OptionEntry, u8> = Count::new(64);
/// An id.
pub const ID_MAX: Bytes<u16> = Bytes::new(48);
/// A path to a device item, and the name of an API crate.
pub const PATH_MAX: Bytes<u16> = Bytes::new(200);
/// The symbol of a unit.
pub const SYMBOL_MAX: Bytes<u16> = Bytes::new(32);
/// A label, a title, and a text that is a value.
pub const LABEL_MAX: Bytes<u16> = Bytes::new(120);
/// A help text, and the sentence that says why something is off.
pub const HELP_MAX: Bytes<u16> = Bytes::new(300);
/// The text of a [text block](crate::Kind::Text).
pub const TEXT_BLOCK_MAX: Bytes<u16> = Bytes::new(2_000);
/// Rows of a table of a module.
pub const TABLE_ROWS_MAX: Count<TableRow, u16> = Count::new(1_000);
/// Columns of a table of a module.
pub const TABLE_COLUMNS_MAX: Count<TableColumn, u8> = Count::new(32);
/// Batches of changes in one second.
pub const BATCHES_PER_SECOND_MAX: Count<BatchEntry, u8> = Count::new(30);
/// Changes in one batch. The cells of a table don't count, they have the limits of the table.
pub const BATCH_VALUES_MAX: Count<BatchValue, u16> = Count::new(256);
/// Open copies of one panel.
pub const OPEN_COPIES_MAX: Count<OpenCopy, u8> = Count::new(8);
/// Width and height of a picture.
pub const PICTURE_SIDE_MAX: Count<PicturePixel, u16> = Count::new(2_048);
/// Pictures in one second.
pub const PICTURES_PER_SECOND_MAX: Count<Picture, u8> = Count::new(30);
/// Bytes of pictures in one second.
pub const PICTURE_BYTES_PER_SECOND_MAX: Bytes<u32> = Bytes::new(64_000_000);

/// One of the limits, to check a number against it and to say which one was passed.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[expect(missing_docs, reason = "each is the constant it returns in `max`")]
pub enum Limit {
    Panels,
    MenuEntries,
    ProgramDescription,
    DeviceDescription,
    Nodes,
    Depth,
    GridColumns,
    GridRows,
    GridSpan,
    FreeSide,
    Uses,
    Units,
    Conditions,
    Options,
    Id,
    Path,
    Symbol,
    Label,
    Help,
    TextBlock,
    TableRows,
    TableColumns,
    BatchesPerSecond,
    BatchValues,
    OpenCopies,
    PictureSide,
    PicturesPerSecond,
    PictureBytesPerSecond,
}

/// A number is above its limit.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct OverLimit {
    /// The limit that was passed.
    pub limit: Limit,
    /// The number that was found.
    pub found: usize,
}

impl Limit {
    /// Every limit.
    pub const ALL: [Self; 28] = [
        Self::Panels,
        Self::MenuEntries,
        Self::ProgramDescription,
        Self::DeviceDescription,
        Self::Nodes,
        Self::Depth,
        Self::GridColumns,
        Self::GridRows,
        Self::GridSpan,
        Self::FreeSide,
        Self::Uses,
        Self::Units,
        Self::Conditions,
        Self::Options,
        Self::Id,
        Self::Path,
        Self::Symbol,
        Self::Label,
        Self::Help,
        Self::TextBlock,
        Self::TableRows,
        Self::TableColumns,
        Self::BatchesPerSecond,
        Self::BatchValues,
        Self::OpenCopies,
        Self::PictureSide,
        Self::PicturesPerSecond,
        Self::PictureBytesPerSecond,
    ];

    /// The largest number it allows, and what it counts.
    const fn parts(self) -> (u32, &'static str) {
        /// The number of a `u8` count.
        const fn small<U>(n: Count<U, u8>) -> u32 {
            n.get() as u32
        }
        /// The number of a `u16` count.
        const fn wide<U>(n: Count<U, u16>) -> u32 {
            n.get() as u32
        }
        /// The number of bytes of a text.
        const fn text(n: Bytes<u16>) -> u32 {
            n.get() as u32
        }
        match self {
            Self::Panels => (small(PANELS_MAX), "panels"),
            Self::MenuEntries => (small(MENU_ENTRIES_MAX), "menu entries"),
            Self::ProgramDescription => (PROGRAM_DESCRIPTION_MAX.get(), "bytes in a panel"),
            Self::DeviceDescription => {
                (DEVICE_DESCRIPTION_MAX.get(), "bytes in a panel of a device")
            }
            Self::Nodes => (wide(NODES_MAX), "nodes"),
            Self::Depth => (small(DEPTH_MAX), "levels of nodes"),
            Self::GridColumns => (small(GRID_COLUMNS_MAX), "columns of a grid"),
            Self::GridRows => (wide(GRID_ROWS_MAX), "rows of a grid"),
            Self::GridSpan => (wide(GRID_SPAN_MAX), "columns or rows under one part"),
            Self::FreeSide => (wide(FREE_SIDE_MAX), "points on a side of a free area"),
            Self::Uses => (wide(USES_MAX), "used entries"),
            Self::Units => (small(UNITS_MAX), "units"),
            Self::Conditions => (small(CONDITIONS_MAX), "conditions of a node"),
            Self::Options => (small(OPTIONS_MAX), "options of a choice"),
            Self::Id => (text(ID_MAX), "bytes in an id"),
            Self::Path => (text(PATH_MAX), "bytes in a path"),
            Self::Symbol => (text(SYMBOL_MAX), "bytes in a unit"),
            Self::Label => (text(LABEL_MAX), "bytes in a label"),
            Self::Help => (text(HELP_MAX), "bytes in a help text or reason"),
            Self::TextBlock => (text(TEXT_BLOCK_MAX), "bytes in a text block"),
            Self::TableRows => (wide(TABLE_ROWS_MAX), "rows of a table"),
            Self::TableColumns => (small(TABLE_COLUMNS_MAX), "columns of a table"),
            Self::BatchesPerSecond => (small(BATCHES_PER_SECOND_MAX), "batches in a second"),
            Self::BatchValues => (wide(BATCH_VALUES_MAX), "changes in a batch"),
            Self::OpenCopies => (small(OPEN_COPIES_MAX), "open copies of a panel"),
            Self::PictureSide => (wide(PICTURE_SIDE_MAX), "pixels on a side of a picture"),
            Self::PicturesPerSecond => (small(PICTURES_PER_SECOND_MAX), "pictures in a second"),
            Self::PictureBytesPerSecond => (
                PICTURE_BYTES_PER_SECOND_MAX.get(),
                "bytes of pictures in a second",
            ),
        }
    }

    /// The largest number it allows.
    #[must_use]
    pub const fn max(self) -> u32 {
        self.parts().0
    }

    /// Refuses a number above the limit.
    pub fn check(self, found: usize) -> Result<(), OverLimit> {
        if u32::try_from(found).is_ok_and(|n| n <= self.max()) {
            Ok(())
        } else {
            Err(OverLimit { limit: self, found })
        }
    }
}

impl core::fmt::Display for OverLimit {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let (max, what) = self.limit.parts();
        write!(f, "{} {what}, at most {max} are allowed", self.found)
    }
}

/// Holds something to a limit per second: batches, pictures, or the bytes of pictures.
///
/// It counts in windows of one second that start with the first thing after the last window. A window never takes more
/// than the limit.
#[derive(Copy, Clone, Debug)]
pub struct RateGate {
    limit: Limit,
    window: Option<Millis<u64>>,
    used: u32,
}

impl RateGate {
    /// A gate for `limit`, one of those per second.
    #[must_use]
    pub const fn new(limit: Limit) -> Self {
        Self {
            limit,
            window: None,
            used: 0,
        }
    }

    /// Whether `amount` more may pass at `now`, a time that never goes back. What is refused does not count.
    pub fn admit(&mut self, now: Millis<u64>, amount: u32) -> bool {
        let fresh = match self.window {
            Some(start) => now.get().saturating_sub(start.get()) >= 1_000,
            None => true,
        };
        if fresh {
            self.window = Some(now);
            self.used = 0;
        }
        match self.used.checked_add(amount) {
            Some(used) if used <= self.limit.max() => {
                self.used = used;
                true
            }
            _ => false,
        }
    }
}
