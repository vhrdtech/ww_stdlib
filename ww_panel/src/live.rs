//! What a running module and its reader tell each other: [`Batch`]es of [`Change`]s one way, [`Event`]s the other.

use crate::types::{Node, UseIndex, Value};
#[cfg(feature = "std")]
use crate::types::{NodeOwned, ValueOwned};
use ww_api::prelude::*;
use ww_si::{Count, Index, Seq};

ww_si::unit! {
    /// One pixel of a picture's side.
    pub struct PicturePixel = "px" (long "pixel"), base;
    /// One row of a table of a module.
    pub struct TableRow = "row" (long "row"), base;
    /// One change of a description.
    pub struct Revised = "rev" (long "revision"), base;
    /// One event of a panel.
    pub struct PanelEvent = "event" (long "event"), base;
}

/// The revision of a description. A module raises it when it [replaces a section](Change::Section).
pub type Revision = Index<Revised, u32>;
/// The number of an event, one higher for each event of an open panel.
pub type EventNumber = Seq<PanelEvent, u32>;

/// Changes that belong together: a reader applies all of them or none.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq)
)]
pub struct Batch<'i> {
    /// The revision that the changes belong to. A reader with another one drops the batch and opens the panel again.
    pub revision: Revision,
    /// The last event the module has seen. A reader ignores values for a control with a newer event.
    pub seen: Option<EventNumber>,
    /// Whether these are all values: the first batch after an open. Entries that are not in it have no value.
    pub full: bool,
    /// The changes, in the order they are applied.
    pub changes: RefVec<'i, Change<'i>>,
}

/// One change of an open panel.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq),
    ww_repr = unib32
)]
pub enum Change<'i> {
    /// A new value.
    Value {
        /// A [value](crate::UseKind::Value) of the module.
        of: UseIndex,
        /// What it is now.
        value: Value<'i>,
    },
    /// New rows of a table.
    Rows {
        /// A [table](crate::UseKind::Table) of the module.
        of: UseIndex,
        /// How many rows the table has now. Rows past it are gone.
        rows: Count<TableRow, u16>,
        /// The row the cells start at.
        first: Index<TableRow, u16>,
        /// The cells, row by row. Whole rows only.
        cells: RefVec<'i, Value<'i>>,
    },
    /// Switches a control off.
    Off {
        /// The id of the node.
        node: &'i str,
        /// The sentence that says why.
        why: &'i str,
    },
    /// Lets a control be on again, unless a condition keeps it off.
    On {
        /// The id of the node.
        node: &'i str,
    },
    /// Puts other nodes into a section. They can use only what the panel lists already.
    Section {
        /// The id of the section.
        node: &'i str,
        /// Its new content. A parent is a number in this list, `None` for the section itself.
        nodes: RefVec<'i, Node<'i>>,
    },
    /// A few lines of a picture. The picture shows once its last line is there.
    Strip {
        /// The id of the canvas.
        node: &'i str,
        /// The width of the picture.
        width: Count<PicturePixel, u16>,
        /// The height of the picture.
        height: Count<PicturePixel, u16>,
        /// The line the pixels start at.
        first: Index<PicturePixel, u16>,
        /// Whole lines from left to right, each pixel as red, green, blue and opacity.
        rgba: RefVec<'i, u8>,
    },
}

/// What a person or a checked command did to a control of the module.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq)
)]
pub struct Event<'i> {
    /// The number of the event.
    pub number: EventNumber,
    /// The id of the node.
    pub node: &'i str,
    /// What happened.
    pub what: Act<'i>,
}

/// The kinds of events.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq),
    ww_repr = unib32
)]
pub enum Act<'i> {
    /// A field, slider, switch or choice has a new value.
    Set(Value<'i>),
    /// A button was pressed.
    Press,
}

/// Why a module did not take an event.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq, Eq),
    display,
    ww_repr = unib32
)]
pub enum ActError<'i> {
    /// {why}
    Refused {
        /// A sentence for the person.
        why: &'i str,
    },
    /// The panel is not open
    NotOpen,
    /// The panel has no such control
    NoSuchNode,
}
ww_api::api_error!(ActError<'i>);
