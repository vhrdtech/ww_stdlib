//! What is wrong with a panel, and the sentence for it.

use crate::limits::OverLimit;
use crate::text::{TextFault, is_hidden};
use crate::types::{NodeIndex, UnitIndex, UseIndex};
use ww_api::shrink_wrap::Error;

/// What is wrong with a panel, and where.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct PanelError<'i> {
    /// The part of the panel.
    pub place: Place,
    /// The id of the part, empty where it has none or none could be read.
    pub id: &'i str,
    /// What is wrong with it.
    pub fault: Fault,
}

/// A part of a panel.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Place {
    /// The panel as a whole.
    Panel,
    /// A node.
    Node(NodeIndex),
    /// An entry that the panel uses.
    Use(UseIndex),
    /// A unit.
    Unit(UnitIndex),
    /// A change of a batch, by its place in it.
    Change(u16),
}

/// What is wrong.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Fault {
    /// The bytes are no panel.
    Malformed(Error),
    /// There is too much of something.
    OverLimit(OverLimit),
    /// A text can't be shown.
    Text(Part, TextFault),
    /// Two parts have one id.
    SameId,
    /// Neither the part nor what it uses has a help text.
    NoHelp,
    /// The nodes are not in order.
    Tree(TreeFault),
    /// The place of a part in a grid or a free area can't be right.
    Position(PositionFault),
    /// A part uses something that it can't use.
    Binding(BindingFault),
    /// A number can't be right.
    Number(NumberFault),
    /// The rows of a table or the lines of a picture don't fit it.
    Shape,
    /// The panel has no such node.
    NoSuchNode,
}

/// The text a [`Fault::Text`] is about.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Part {
    /// The id.
    Id,
    /// The label, or the title.
    Label,
    /// The help text.
    Help,
    /// The sentence that says why a part is off.
    Why,
    /// The path to a device item.
    Path,
    /// The name of an API crate.
    Api,
    /// The symbol of a unit.
    Unit,
    /// The text of a text block.
    Text,
    /// A text that is a value.
    Value,
}

/// What is wrong with the order of nodes.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum TreeFault {
    /// The parent is not before the node, or other nodes stand between the parent's children.
    Order,
    /// The parent is a widget, which holds no nodes.
    NoContainer,
}

/// What is wrong with a place in a grid or a free area.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum PositionFault {
    /// The container needs a place, and the node has none.
    Missing,
    /// The container has no such places: a cell outside a grid, points outside a free area.
    WrongKind,
    /// It reaches past the last column, or past the edge of the area.
    Outside,
    /// It covers nothing, or the area has no size.
    Empty,
    /// Another node has one of its cells already.
    Taken,
}

/// What is wrong with a use.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BindingFault {
    /// The panel lists no entry with this number.
    NoSuchUse,
    /// This kind of node can't use this kind of entry.
    WrongKind,
    /// The value holds something else: text for a switch, a number compared with a text.
    WrongType,
    /// A panel of a device uses only the level it was found at.
    NotFromDevice,
    /// Only a panel of a device has a level it was found at.
    NoSelf,
}

/// What is wrong with a number.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum NumberFault {
    /// More than 9 decimals, or a number of digits to show outside 1 to 9.
    Digits,
    /// The panel lists no unit with this number.
    NoSuchUnit,
    /// The units measure different things.
    OtherQuantity,
    /// Two numbers of a range are read on different scales, °C and K.
    OtherScale,
    /// The upper end is below the lower one.
    EmptyRange,
    /// A step or a span of time has to be above 0.
    NotPositive,
}

impl From<Error> for Fault {
    fn from(e: Error) -> Self {
        Self::Malformed(e)
    }
}

impl From<OverLimit> for Fault {
    fn from(over: OverLimit) -> Self {
        Self::OverLimit(over)
    }
}

impl From<BindingFault> for Fault {
    fn from(fault: BindingFault) -> Self {
        Self::Binding(fault)
    }
}

impl From<PositionFault> for Fault {
    fn from(fault: PositionFault) -> Self {
        Self::Position(fault)
    }
}

impl From<NumberFault> for Fault {
    fn from(fault: NumberFault) -> Self {
        Self::Number(fault)
    }
}

/// Characters of an id in a message.
const ID_SHOWN: usize = 48;

impl core::fmt::Display for PanelError<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.place {
            Place::Panel => return self.fault.fmt(f),
            Place::Node(i) => write!(f, "node {}", i.get())?,
            Place::Use(i) => write!(f, "used entry {}", i.get())?,
            Place::Unit(i) => write!(f, "unit {}", i.get())?,
            Place::Change(i) => write!(f, "change {i}")?,
        }
        if !self.id.is_empty() {
            // the id may be what is wrong: hidden characters are written as numbers, a long one is cut
            f.write_str(" `")?;
            for c in self.id.chars().take(ID_SHOWN) {
                if is_hidden(c) {
                    c.escape_unicode().fmt(f)?;
                } else {
                    c.fmt(f)?;
                }
            }
            f.write_str("`")?;
        }
        write!(f, ": {}", self.fault)
    }
}

impl core::error::Error for PanelError<'_> {}

impl core::error::Error for Fault {}

impl core::fmt::Display for Fault {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Malformed(e) => return write!(f, "these bytes are no panel: {e}"),
            Self::OverLimit(over) => return over.fmt(f),
            Self::Text(part, fault) => return write!(f, "{}: {fault}", part.name()),
            Self::SameId => "another part has this id already",
            Self::NoHelp => "a help text is missing, here or at the entry it uses",
            Self::Tree(TreeFault::Order) => {
                "its container has to stand before it, with nothing else between"
            }
            Self::Tree(TreeFault::NoContainer) => "it stands in a part that holds no others",
            Self::Position(PositionFault::Missing) => {
                "a part of a grid needs its cell, and a part of a free area its place and size"
            }
            Self::Position(PositionFault::WrongKind) => "its container has no such places",
            Self::Position(PositionFault::Outside) => "it reaches out of its container",
            Self::Position(PositionFault::Empty) => "it has no size",
            Self::Position(PositionFault::Taken) => {
                "another part has this cell of the grid already"
            }
            Self::Binding(BindingFault::NoSuchUse) => {
                "it uses an entry that the panel doesn't list"
            }
            Self::Binding(BindingFault::WrongKind) => "it can't use an entry of this kind",
            Self::Binding(BindingFault::WrongType) => "the value holds something else",
            Self::Binding(BindingFault::NotFromDevice) => {
                "a panel of a device uses only items of its own level, `self`"
            }
            Self::Binding(BindingFault::NoSelf) => "only a panel of a device can use `self`",
            Self::Number(NumberFault::Digits) => "1 to 9 digits are possible",
            Self::Number(NumberFault::NoSuchUnit) => {
                "a number has a unit that the panel doesn't list"
            }
            Self::Number(NumberFault::OtherQuantity) => "the units measure different things",
            Self::Number(NumberFault::OtherScale) => "the numbers are read on different scales",
            Self::Number(NumberFault::EmptyRange) => "the maximum is below the minimum",
            Self::Number(NumberFault::NotPositive) => "a step or a span has to be above 0",
            Self::Shape => "the data doesn't fit the table or picture",
            Self::NoSuchNode => "the panel has no such part, or it can't do this",
        })
    }
}

impl Part {
    /// How messages call it.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Label => "label",
            Self::Help => "help",
            Self::Why => "why",
            Self::Path => "path",
            Self::Api => "api",
            Self::Unit => "unit",
            Self::Text => "text",
            Self::Value => "value",
        }
    }
}
