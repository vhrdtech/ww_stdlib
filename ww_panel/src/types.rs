//! The description of a panel: [`Panel`] and everything in it.

use ww_api::prelude::*;
use ww_si::exact_units::{MarkerId, Prefix, SIExpr};
#[cfg(feature = "std")]
use ww_si::exact_units::{MarkerIdOwned, SIExprOwned};
use ww_si::{Count, Index};

ww_si::unit! {
    /// One node of a panel.
    pub struct PanelNode = "node" (long "node"), base;
    /// One entry of what a panel uses.
    pub struct PanelUse = "use" (long "use"), base;
    /// One entry of a panel's list of units.
    pub struct PanelUnitEntry = "unit" (long "unit"), base;
    /// A point of a layout: the size of the reader's own texts and controls is given in it, whatever the screen.
    pub struct LayoutPoint = "pt" (long "point"), base;
    /// One column of a grid.
    pub struct GridColumn = "column" (long "column"), base;
    /// One row of a grid.
    pub struct GridRow = "row" (long "row"), base;
    /// One digit of a number.
    pub struct Digit = "digit" (long "digit"), base;
}

/// The number of a node: its place in [`Panel::nodes`].
pub type NodeIndex = Index<PanelNode, u16>;
/// The number of an entry in [`Panel::uses`].
pub type UseIndex = Index<PanelUse, u8>;
/// The number of an entry in [`Panel::units`].
pub type UnitIndex = Index<PanelUnitEntry, u8>;

/// A length in a [free area](Kind::Free).
pub type Points = Count<LayoutPoint, u16>;

/// The version of the words that this crate knows. A new kind, comparison or limit on a control raises it.
pub const WORDS: WordsVersion = WordsVersion(1);

/// A version of the words of a panel.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    transparent,
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)
)]
pub struct WordsVersion(pub u16);

/// The description of one panel.
///
/// The nodes stand before the lists they refer to, so that a walk over them never touches the units.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq)
)]
pub struct Panel<'i> {
    /// Permanent id, unique among the panels of a module or device.
    pub id: &'i str,
    /// Shown at the head of the panel.
    pub title: &'i str,
    /// What the panel is for. May be empty.
    pub help: &'i str,
    /// The version of the words it is written in.
    pub words: WordsVersion,
    /// The parts of the panel in drawing order, a parent before its children.
    pub nodes: RefVec<'i, Node<'i>>,
    /// Everything the panel reads, writes or calls. The device items that nodes name by path stand last.
    pub uses: RefVec<'i, Use<'i>>,
    /// The units of its numbers.
    pub units: RefVec<'i, PanelUnit<'i>>,
}

/// One thing that a panel uses.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq)
)]
pub struct Use<'i> {
    /// Permanent id, unique among the entries of the panel. Empty for an [item](UseKind::Item).
    pub id: &'i str,
    /// What it is. Empty for an [item](UseKind::Item), whose API documents it.
    pub help: &'i str,
    /// Which kind of thing it is.
    pub kind: UseKind<'i>,
}

/// The kinds of things a panel uses.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq),
    ww_repr = unib32
)]
pub enum UseKind<'i> {
    /// A device with an API. The person picks which one, so the panel never names a serial number.
    Device {
        /// The crate of the API.
        api: &'i str,
    },
    /// A track recorded from a stream of a device.
    Track {
        /// The [device](UseKind::Device), `None` for the level the panel was found at (`self`).
        device: Option<UseIndex>,
        /// The path of names to the stream: `output.voltage_samples`.
        path: &'i str,
    },
    /// A setting of the module, named by the entry's id.
    Setting,
    /// A value that the module sends and gets.
    Value {
        /// What it holds.
        holds: ValueType,
        /// The unit of a number, `None` for a plain one.
        unit: Option<UnitIndex>,
    },
    /// A table that the module sends.
    Table {
        /// Its columns, from left to right.
        columns: RefVec<'i, Column<'i>>,
    },
    /// A call of the module.
    Call {
        /// What the call does to the world.
        effect: CallEffect,
    },
    /// An item of a device: a property, a stream or a method.
    Item {
        /// The [device](UseKind::Device), `None` for the level the panel was found at (`self`).
        device: Option<UseIndex>,
        /// The path of names to the item: `output.voltage`, `can[1].enabled`.
        path: &'i str,
    },
}

/// What a value of a module holds.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    ww_repr = unib32
)]
pub enum ValueType {
    /// A number.
    Number,
    /// On or off.
    Bool,
    /// Text.
    Text,
}

/// What a call of a module does, in the words of WireWeaver's `#[effect(..)]`.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    ww_repr = unib32
)]
pub enum CallEffect {
    /// Changes nothing.
    Read,
    /// Changes something that can be changed back.
    Edit,
    /// Deletes or overwrites something.
    Destructive,
    /// Moves, heats or powers something.
    Actuate,
    /// Sends something out.
    Outbound,
    /// Restarts something.
    Reset,
}

/// A column of a table.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq)
)]
pub struct Column<'i> {
    /// Permanent id, unique in the table.
    pub id: &'i str,
    /// The head of the column, empty to show the id.
    pub label: &'i str,
    /// The unit of its numbers.
    pub unit: Option<UnitIndex>,
}

/// A unit that numbers of the panel are written in.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq)
)]
pub struct PanelUnit<'i> {
    /// As written after a number, prefix and all: `mV`. A display shows it without a table of units.
    pub symbol: &'i str,
    /// The factor between the symbol and `unit`: `Milli` for `mV`.
    pub prefix: Prefix,
    /// The unit without the prefix. A unit of `exact_units` is a reference, any other stands in full.
    pub unit: SIExpr<'i>,
    /// The scale the number is read on, when it has a zero of its own: `exact_units::Celsius` for `°C`, whose `unit`
    /// is the kelvin. `None` for a number that counts from the zero of its unit.
    pub scale: Option<MarkerId<'i>>,
}

/// An exact decimal number with its unit: 2.50 V is 250 with 2 decimals.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq)
)]
pub struct Number {
    /// Every digit of the number, without the decimal point.
    pub digits: i32,
    /// How many of the digits stand after the decimal point.
    pub decimals: Count<Digit, u8>,
    /// Its unit, `None` for a plain number.
    pub unit: Option<UnitIndex>,
}

/// A constant of a panel, or a value that a module sends.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq),
    ww_repr = unib32
)]
pub enum Value<'i> {
    /// There is no value now.
    Missing,
    /// On or off.
    Bool(bool),
    /// A number with its unit.
    Number(Number),
    /// Text, also the name of an enum's variant.
    Text(&'i str),
}

/// One part of a panel: a widget, or a container for others.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq)
)]
pub struct Node<'i> {
    /// Permanent id, unique in the panel. Layouts, agents and tests name the part by it.
    pub id: &'i str,
    /// The container it stands in, `None` at the top.
    pub parent: Option<NodeIndex>,
    /// Its label, or the title of a section.
    pub label: &'i str,
    /// Its tooltip. Empty where the entry it uses, or the API of a device item, has the text.
    pub help: &'i str,
    /// The version of the words that a reader must know to show it right, see [`Node::is_understood`].
    pub needs: WordsVersion,
    /// It is off while any of these holds.
    pub conditions: RefVec<'i, Condition<'i>>,
    /// Where it stands in a [grid](Kind::Grid) or a [free area](Kind::Free), `None` in any other container.
    pub position: Option<Position>,
    /// What it is.
    pub kind: Kind<'i>,
}

/// Where a node stands in its container.
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    ww_repr = unib32
)]
pub enum Position {
    /// In a [grid](Kind::Grid). No two nodes share a cell.
    Cell {
        /// The first column it covers.
        column: Index<GridColumn, u8>,
        /// The first row it covers.
        row: Index<GridRow, u16>,
        /// How many columns it covers.
        columns: Count<GridColumn, u8>,
        /// How many rows it covers.
        rows: Count<GridRow, u16>,
    },
    /// In a [free area](Kind::Free). Where two nodes overlap, the later one lies above and gets the clicks.
    Points {
        /// From the left edge of the area.
        x: Points,
        /// From the upper edge of the area.
        y: Points,
        /// Its width.
        width: Points,
        /// Its height.
        height: Points,
    },
}

/// The kinds of nodes.
///
/// A reader that doesn't know a container shows what stands in it in order, as it shows a section. The order of the
/// nodes is also the order in which the keyboard goes through them, in every container.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq),
    ww_repr = unib32
)]
pub enum Kind<'i> {
    /// A container with a title.
    Section,
    /// A container that shows one child at a time.
    Tabs,
    /// A container whose children stand side by side.
    Row,
    /// A block of plain text.
    Text {
        /// The text, with `\n` between its lines.
        text: &'i str,
    },
    /// A value that is only shown.
    Reading {
        /// What it shows.
        of: UseIndex,
        /// How many significant digits it shows, `None` for as many as the value has.
        digits: Option<Count<Digit, u8>>,
        /// Above this the value is shown as a warning.
        warn_above: Option<Number>,
        /// Below this the value is shown as a warning.
        warn_below: Option<Number>,
    },
    /// A value to type in.
    Field {
        /// What it sets.
        to: UseIndex,
        /// Narrows the range from below. It never widens the range of a device item.
        min: Option<Number>,
        /// Narrows the range from above. It never widens the range of a device item.
        max: Option<Number>,
        /// The step of plus and minus.
        step: Option<Number>,
    },
    /// A value to drag.
    Slider {
        /// What it sets.
        to: UseIndex,
        /// Narrows the range from below. It never widens the range of a device item.
        min: Option<Number>,
        /// Narrows the range from above. It never widens the range of a device item.
        max: Option<Number>,
        /// The step between two places.
        step: Option<Number>,
    },
    /// On or off.
    Switch {
        /// What it sets.
        to: UseIndex,
    },
    /// One of a few values.
    Choice {
        /// What it sets.
        to: UseIndex,
        /// What can be chosen. Empty for the variants that the API of a device item has.
        options: RefVec<'i, ChoiceOption<'i>>,
    },
    /// Calls something.
    Button {
        /// What it calls.
        does: UseIndex,
    },
    /// How far something is.
    Progress {
        /// The value it shows.
        of: UseIndex,
        /// The value at the start, `None` for 0.
        min: Option<Number>,
        /// The value at the end, `None` for 100 %.
        max: Option<Number>,
    },
    /// A state in a word.
    Status {
        /// What it shows.
        of: UseIndex,
    },
    /// A small chart of the last samples.
    Chart {
        /// What it shows.
        of: UseIndex,
        /// How much time it shows, `None` to leave it to the reader.
        span: Option<Number>,
    },
    /// Rows and columns.
    Table {
        /// What it shows.
        of: UseIndex,
    },
    /// The form of all settings of the module.
    SettingsForm,
    /// A place that the module draws.
    Canvas {
        /// What the module sends for it.
        draws: CanvasContent,
    },
    /// A container that places its children in cells. Its rows are as high as their content.
    Grid {
        /// How many columns of one width it has.
        columns: Count<GridColumn, u8>,
    },
    /// A container that places its children by points. A reader with less room scales the area or scrolls it.
    Free {
        /// The width of the area.
        width: Points,
        /// The height of the area.
        height: Points,
    },
}

/// One value of a [choice](Kind::Choice).
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq)
)]
pub struct ChoiceOption<'i> {
    /// The value that is set.
    pub value: Value<'i>,
    /// How it is called, empty to show the value.
    pub label: &'i str,
}

/// What a module sends for a [canvas](Kind::Canvas).
#[derive_shrink_wrap(
    borrowed,
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Copy, Clone, Debug, PartialEq, Eq),
    ww_repr = unib32
)]
pub enum CanvasContent {
    /// Marks on scales, which the reader draws.
    Marks,
    /// A picture.
    Picture,
}

/// Something that switches a node off, with the sentence that says why.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq)
)]
pub struct Condition<'i> {
    /// The value that is compared.
    pub of: UseIndex,
    /// The comparison. The node is off while it holds.
    pub test: Comparison<'i>,
    /// Shown while the node is off.
    pub why: &'i str,
}

/// A comparison of a value with a constant.
#[derive_shrink_wrap(
    owned(feature = "std"),
    cfg_attr_borrowed(feature = "defmt", derive(defmt::Format)),
    derive(Clone, Debug, PartialEq),
    ww_repr = unib32
)]
pub enum Comparison<'i> {
    /// The value is this one.
    Is(Value<'i>),
    /// The value is another one.
    IsNot(Value<'i>),
    /// The value is above this number.
    Above(Number),
    /// The value is below this number.
    Below(Number),
}

impl Kind<'_> {
    /// Whether nodes may stand in it. A kind this crate doesn't know may be a container.
    #[must_use]
    pub const fn is_container(&self) -> bool {
        matches!(
            self,
            Kind::Section
                | Kind::Tabs
                | Kind::Row
                | Kind::Grid { .. }
                | Kind::Free { .. }
                | Kind::Unknown(_)
        )
    }

    /// The entry the node shows, sets or calls.
    #[must_use]
    pub const fn binding(&self) -> Option<UseIndex> {
        match self {
            Kind::Reading { of, .. }
            | Kind::Progress { of, .. }
            | Kind::Status { of }
            | Kind::Chart { of, .. }
            | Kind::Table { of } => Some(*of),
            Kind::Field { to, .. }
            | Kind::Slider { to, .. }
            | Kind::Switch { to }
            | Kind::Choice { to, .. } => Some(*to),
            Kind::Button { does } => Some(*does),
            Kind::Section
            | Kind::Tabs
            | Kind::Row
            | Kind::Grid { .. }
            | Kind::Free { .. }
            | Kind::Text { .. }
            | Kind::SettingsForm
            | Kind::Canvas { .. }
            | Kind::Unknown(_) => None,
        }
    }
}

impl Node<'_> {
    /// Whether this crate knows everything the node asks for. A reader keeps a control off where it does not: a newer
    /// limit on it would be lost.
    #[must_use]
    pub fn is_understood(&self) -> bool {
        self.needs <= WORDS
            && !matches!(self.kind, Kind::Unknown(_))
            && self
                .conditions
                .iter()
                .all(|c| c.is_ok_and(|c| c.is_understood()))
    }
}

impl Condition<'_> {
    /// Whether this crate knows the comparison.
    #[must_use]
    pub const fn is_understood(&self) -> bool {
        !matches!(self.test, Comparison::Unknown(_))
    }
}

impl Number {
    /// The number without its unit, rounded to an `f64`.
    #[must_use]
    pub fn to_f64(&self) -> f64 {
        let mut scale = 1.0;
        for _ in 0..self.decimals.get() {
            scale *= 10.0;
        }
        f64::from(self.digits) / scale
    }
}
