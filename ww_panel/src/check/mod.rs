//! [`check`]: judges the bytes of a panel from anywhere before anything of it is shown.

mod fault;

pub use fault::{
    BindingFault, Fault, NumberFault, PanelError, Part, Place, PositionFault, TreeFault,
};

use crate::limits::{DEPTH_MAX, Limit};
use crate::live::{Act, Batch, Change, Event};
use crate::reader::{Items, PanelReader};
use crate::text::{TextFault, check_id, check_path, check_text};
use crate::types::{
    ChoiceOption, Column, Comparison, Condition, Kind, Node, NodeIndex, Number, PanelUnit,
    Position, UnitIndex, Use, UseIndex, UseKind, Value, ValueType,
};
use ww_api::shrink_wrap::raw_unsized::RawUnsized;
use ww_api::shrink_wrap::{BufReader, Error, RefVec};
use ww_si::exact_units::{Dim, MarkerId, UnitTable, tree};

/// Where a panel comes from. It decides the size a panel may have and what it may use.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Origin {
    /// A program, a script or a file on the PC.
    Program,
    /// The firmware of a device. It uses only the level it was found at.
    Device,
}

type Checked = Result<(), Fault>;

/// Checks the bytes of a panel: they decode, keep every [limit](crate::limits), and each part uses what it can use.
///
/// `units` resolves the units that are only named, `units::TABLE` of `exact_units` on a host. Numbers in a unit it
/// doesn't list are not compared. The check needs no heap, its work is bounded by the limits, and it never panics.
///
/// What a newer version added is no error: a reader keeps such a part off, see [`Node::is_understood`]. Whether an
/// item exists in the API of its device is not known here.
pub fn check<'i, T: UnitTable + ?Sized>(
    bytes: &'i [u8],
    origin: Origin,
    units: &T,
) -> Result<(), PanelError<'i>> {
    let limit = match origin {
        Origin::Program => Limit::ProgramDescription,
        Origin::Device => Limit::DeviceDescription,
    };
    limit.check(bytes.len()).map_err(|e| whole(e.into()))?;
    let panel = PanelReader::new(bytes).map_err(|e| whole(e.into()))?;
    let checker = Checker::new(&panel, origin, units).map_err(whole)?;
    check_head(&panel).map_err(whole)?;
    checker.units()?;
    checker.uses()?;
    checker.nodes(
        &|| checker.nodes.clone(),
        |id, at| unique(id, ids(checker.nodes.clone()), at),
        &core::iter::empty(),
        0,
    )
}

/// Checks a batch of a running module against its panel, as it is after the sections replaced so far.
///
/// `panel` are bytes that passed [`check`]. How often batches come is for a [`RateGate`](crate::RateGate).
pub fn check_batch<'i, T: UnitTable + ?Sized>(
    panel: &'i [u8],
    batch: &Batch<'i>,
    units: &T,
) -> Result<(), PanelError<'i>> {
    let panel = PanelReader::new(panel).map_err(|e| whole(e.into()))?;
    let checker = Checker::new(&panel, Origin::Program, units).map_err(whole)?;
    Limit::BatchValues
        .check(batch.changes.len())
        .map_err(|e| whole(e.into()))?;
    for (at, change) in (0..=u16::MAX).zip(batch.changes.iter()) {
        let place = Place::Change(at);
        let change = change.map_err(|e| at_place(place, "", e.into()))?;
        let node = match &change {
            Change::Off { node, .. }
            | Change::On { node }
            | Change::Section { node, .. }
            | Change::Strip { node, .. } => *node,
            Change::Value { .. } | Change::Rows { .. } | Change::Unknown(_) => "",
        };
        if let Change::Section { nodes, .. } = &change {
            checker.section(node, nodes, |fault| at_place(place, node, fault))?;
        } else {
            checker
                .change(&change)
                .map_err(|fault| at_place(place, node, fault))?;
        }
    }
    Ok(())
}

/// Checks an event for a module: its node is a control of the module and can do this. `panel` as in [`check_batch`].
pub fn check_event<'i, T: UnitTable + ?Sized>(
    panel: &'i [u8],
    event: &Event<'i>,
    units: &T,
) -> Result<(), PanelError<'i>> {
    let panel = PanelReader::new(panel).map_err(|e| whole(e.into()))?;
    let checker = Checker::new(&panel, Origin::Program, units).map_err(whole)?;
    checker
        .event(event)
        .map_err(|fault| at_place(Place::Panel, event.node, fault))
}

/// An error of the panel as a whole.
fn whole<'i>(fault: Fault) -> PanelError<'i> {
    at_place(Place::Panel, "", fault)
}

fn at_place(place: Place, id: &str, fault: Fault) -> PanelError<'_> {
    PanelError { place, id, fault }
}

/// The ids of a list of nodes or uses, without decoding the rest: the id is the first field of both.
fn ids<'i, T>(items: Items<'i, T>) -> impl Iterator<Item = Result<&'i str, Error>> + Clone
where
    T: ww_api::shrink_wrap::DeserializeShrinkWrap<'i>,
{
    Raws(items).map(|raw| BufReader::new(raw?.0).read())
}

/// The entries of a list, not decoded.
struct Raws<'i, T>(Items<'i, T>);

impl<T> Clone for Raws<'_, T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<'i, T: ww_api::shrink_wrap::DeserializeShrinkWrap<'i>> Iterator for Raws<'i, T> {
    type Item = Result<RawUnsized<'i>, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next_raw()
    }
}

/// Fails when `id` is among the first `before` of `ids`.
fn unique<'i>(
    id: &str,
    ids: impl Iterator<Item = Result<&'i str, Error>>,
    before: usize,
) -> Checked {
    for other in ids.take(before) {
        if other? == id {
            return Err(Fault::SameId);
        }
    }
    Ok(())
}

/// A text of a part, with the name of the part in the error.
fn text(part: Part, text: &str, limit: Limit) -> Checked {
    check_text(text, limit).map_err(|fault| Fault::Text(part, fault))
}

/// A text of a part that has to be there.
fn required(part: Part, value: &str, limit: Limit) -> Checked {
    if value.is_empty() {
        return Err(Fault::Text(part, TextFault::Empty));
    }
    text(part, value, limit)
}

/// What a container asks of the place of its children.
#[derive(Copy, Clone, Default)]
enum Holder {
    /// A widget: nothing stands in it.
    #[default]
    Nothing,
    /// A container that places its children itself.
    InOrder,
    /// A grid with this many columns.
    Grid { columns: u8 },
    /// A free area of this size.
    Free { width: u16, height: u16 },
    /// A container of a newer version, or no container at all.
    Unknown,
}

impl Holder {
    const fn of(kind: &Kind<'_>) -> Self {
        match kind {
            Kind::Section | Kind::Tabs | Kind::Row => Self::InOrder,
            Kind::Grid { columns } => Self::Grid {
                columns: columns.get(),
            },
            Kind::Free { width, height } => Self::Free {
                width: width.get(),
                height: height.get(),
            },
            Kind::Unknown(_) => Self::Unknown,
            _ => Self::Nothing,
        }
    }
}

/// The nodes a node stands in.
#[derive(Default)]
struct Ancestors {
    /// The number of each, and what it asks of its children.
    open: [(u16, Holder); DEPTH_MAX.get() as usize],
    depth: usize,
}

impl Ancestors {
    /// Goes back to the parent of the next node; an error when it is not among the open ones.
    fn back_to(&mut self, parent: Option<u16>) -> Result<Holder, Fault> {
        let Some(parent) = parent else {
            self.depth = 0;
            return Ok(Holder::InOrder);
        };
        let mut open = self.open.iter().take(self.depth).enumerate();
        match open.find(|(_, (node, _))| *node == parent) {
            Some((_, (_, Holder::Nothing))) => Err(Fault::Tree(TreeFault::NoContainer)),
            Some((at, (_, holder))) => {
                self.depth = at.saturating_add(1);
                Ok(*holder)
            }
            None => Err(Fault::Tree(TreeFault::Order)),
        }
    }

    /// Adds the node as one that may get children, `base` levels below the top.
    fn push(&mut self, node: u16, holder: Holder, base: usize) -> Checked {
        let level = self.depth.saturating_add(1);
        Limit::Depth.check(level.saturating_add(base))?;
        if let Some(slot) = self.open.get_mut(self.depth) {
            *slot = (node, holder);
            self.depth = level;
        }
        Ok(())
    }
}

/// The id and the texts of the panel itself.
fn check_head(panel: &PanelReader<'_>) -> Checked {
    let panel = panel.head()?;
    check_id(panel.id).map_err(|e| Fault::Text(Part::Id, e))?;
    required(Part::Label, panel.title, Limit::Label)?;
    text(Part::Help, panel.help, Limit::Help)
}

/// Fails for a part or an area without a size.
fn filled(filled: bool) -> Checked {
    if filled {
        Ok(())
    } else {
        Err(PositionFault::Empty.into())
    }
}

/// Whether a node with this position can stand in `holder`.
fn fits_in(position: Option<Position>, holder: Holder) -> Checked {
    let inside = match (holder, position) {
        (Holder::Unknown, _)
        | (_, Some(Position::Unknown(_)))
        | (Holder::Nothing | Holder::InOrder, None) => return Ok(()),
        (Holder::Grid { .. } | Holder::Free { .. }, None) => {
            return Err(PositionFault::Missing.into());
        }
        (
            Holder::Grid { columns: all },
            Some(Position::Cell {
                column,
                row,
                columns,
                rows,
            }),
        ) => {
            Limit::GridSpan.check(usize::from(columns.get()))?;
            Limit::GridSpan.check(usize::from(rows.get()))?;
            Limit::GridRows
                .check(usize::from(row.get()).saturating_add(usize::from(rows.get())))?;
            filled(columns.get() > 0 && rows.get() > 0)?;
            reaches(column.get().into(), columns.get().into(), all.into())
        }
        (
            Holder::Free {
                width: all_width,
                height: all_height,
            },
            Some(Position::Points {
                x,
                y,
                width,
                height,
            }),
        ) => {
            filled(width.get() > 0 && height.get() > 0)?;
            reaches(x.get(), width.get(), all_width) && reaches(y.get(), height.get(), all_height)
        }
        _ => return Err(PositionFault::WrongKind.into()),
    };
    if inside {
        Ok(())
    } else {
        Err(PositionFault::Outside.into())
    }
}

/// Whether `len` from `start` on ends within `all`.
fn reaches(start: u16, len: u16, all: u16) -> bool {
    start.checked_add(len).is_some_and(|end| end <= all)
}

/// Fails when a node before `node` in the same grid has one of its cells.
fn cell_is_free<'n>(
    node: &Node<'_>,
    before: impl Iterator<Item = Result<Node<'n>, Error>>,
) -> Checked {
    for other in before {
        let other = other?;
        if other.parent != node.parent {
            continue;
        }
        let (Some(a), Some(b)) = (cells(node.position), cells(other.position)) else {
            continue;
        };
        let apart = a.0.end <= b.0.start || b.0.end <= a.0.start;
        let below = a.1.end <= b.1.start || b.1.end <= a.1.start;
        if !apart && !below {
            return Err(PositionFault::Taken.into());
        }
    }
    Ok(())
}

/// The columns and the rows a position covers.
fn cells(position: Option<Position>) -> Option<(core::ops::Range<u16>, core::ops::Range<u16>)> {
    let Some(Position::Cell {
        column,
        row,
        columns,
        rows,
    }) = position
    else {
        return None;
    };
    let left = u16::from(column.get());
    let right = left.saturating_add(columns.get().into());
    let top = row.get();
    Some((left..right, top..top.saturating_add(rows.get())))
}

/// The lists of a panel, and what they are checked against.
struct Checker<'a, 'i, T: ?Sized> {
    nodes: Items<'i, Node<'i>>,
    uses: Items<'i, Use<'i>>,
    units: Items<'i, PanelUnit<'i>>,
    origin: Origin,
    table: &'a T,
}

impl<'a, 'i, T: UnitTable + ?Sized> Checker<'a, 'i, T> {
    fn new(panel: &PanelReader<'i>, origin: Origin, table: &'a T) -> Result<Self, Fault> {
        // the counts first: the checks of one entry walk the lists again
        let nodes = panel.nodes();
        Limit::Nodes.check(nodes.left())?;
        let uses = panel.uses();
        Limit::Uses.check(uses.left())?;
        let units = panel.units();
        Limit::Units.check(units.left())?;
        Ok(Self {
            nodes,
            uses,
            units,
            origin,
            table,
        })
    }

    fn units(&self) -> Result<(), PanelError<'i>> {
        for (at, unit) in (0..=u8::MAX).zip(self.units.clone()) {
            let place = Place::Unit(UnitIndex::new(at));
            let unit = unit.map_err(|e| at_place(place, "", e.into()))?;
            required(Part::Unit, unit.symbol, Limit::Symbol)
                .map_err(|fault| at_place(place, unit.symbol, fault))?;
        }
        Ok(())
    }

    fn uses(&self) -> Result<(), PanelError<'i>> {
        for (at, entry) in (0..=u8::MAX).zip(self.uses.clone()) {
            let place = Place::Use(UseIndex::new(at));
            let entry = entry.map_err(|e| at_place(place, "", e.into()))?;
            self.entry(at, &entry)
                .map_err(|fault| at_place(place, entry.id, fault))?;
        }
        Ok(())
    }

    fn entry(&self, at: u8, entry: &Use<'_>) -> Checked {
        text(Part::Help, entry.help, Limit::Help)?;
        if !matches!(entry.kind, UseKind::Item { .. }) {
            check_id(entry.id).map_err(|e| Fault::Text(Part::Id, e))?;
            unique(entry.id, ids(self.uses.clone()), usize::from(at))?;
        }
        match &entry.kind {
            UseKind::Device { api } => {
                required(Part::Api, api, Limit::Path)?;
                self.program_only()
            }
            UseKind::Track { device, path } | UseKind::Item { device, path } => {
                check_path(path).map_err(|e| Fault::Text(Part::Path, e))?;
                self.device(*device)
            }
            UseKind::Setting | UseKind::Call { .. } => self.program_only(),
            UseKind::Value { holds, unit } => {
                self.program_only()?;
                if unit.is_some() && !matches!(holds, ValueType::Number) {
                    return Err(BindingFault::WrongType.into());
                }
                self.has_unit(*unit)
            }
            UseKind::Table { columns } => {
                self.program_only()?;
                self.columns(columns)
            }
            UseKind::Unknown(_) => Ok(()),
        }
    }

    fn columns(&self, columns: &RefVec<'_, Column<'_>>) -> Checked {
        Limit::TableColumns.check(columns.len())?;
        for (at, column) in columns.iter().enumerate() {
            let column = column?;
            check_id(column.id).map_err(|e| Fault::Text(Part::Id, e))?;
            unique(column.id, columns.iter().map(|c| Ok(c?.id)), at)?;
            text(Part::Label, column.label, Limit::Label)?;
            self.has_unit(column.unit)?;
        }
        Ok(())
    }

    /// Only a program has this kind of entry.
    fn program_only(&self) -> Checked {
        match self.origin {
            Origin::Program => Ok(()),
            Origin::Device => Err(BindingFault::NotFromDevice.into()),
        }
    }

    /// The device of an item: a listed one for a program, `self` for a device.
    fn device(&self, device: Option<UseIndex>) -> Checked {
        match (self.origin, device) {
            (Origin::Device, None) => Ok(()),
            (Origin::Device, Some(_)) => Err(BindingFault::NotFromDevice.into()),
            (Origin::Program, None) => Err(BindingFault::NoSelf.into()),
            (Origin::Program, Some(at)) => match self.used(at)?.kind {
                UseKind::Device { .. } | UseKind::Unknown(_) => Ok(()),
                _ => Err(BindingFault::WrongKind.into()),
            },
        }
    }

    fn used(&self, at: UseIndex) -> Result<Use<'i>, Fault> {
        self.uses
            .clone()
            .pick(usize::from(at.get()))?
            .ok_or(Fault::Binding(BindingFault::NoSuchUse))
    }

    fn unit(&self, at: UnitIndex) -> Result<PanelUnit<'i>, Fault> {
        self.units
            .clone()
            .pick(usize::from(at.get()))?
            .ok_or(Fault::Number(NumberFault::NoSuchUnit))
    }

    fn has_unit(&self, at: Option<UnitIndex>) -> Checked {
        at.map_or(Ok(()), |at| self.unit(at).map(|_| ()))
    }

    /// Checks nodes whose top is `base` levels deep. `outside` are ids they must not take besides their own.
    fn nodes<'n, I: Iterator<Item = Result<Node<'n>, Error>>>(
        &self,
        nodes: &impl Fn() -> I,
        before: impl Fn(&'n str, usize) -> Checked,
        outside: &(impl Iterator<Item = Result<&'i str, Error>> + Clone),
        base: usize,
    ) -> Result<(), PanelError<'n>> {
        let mut ancestors = Ancestors::default();
        for (at, node) in (0..=u16::MAX).zip(nodes()) {
            let place = Place::Node(NodeIndex::new(at));
            let node = node.map_err(|e| at_place(place, "", e.into()))?;
            let mut one = || {
                check_id(node.id).map_err(|e| Fault::Text(Part::Id, e))?;
                before(node.id, usize::from(at))?;
                unique(node.id, outside.clone(), usize::MAX)?;
                let holder = ancestors.back_to(node.parent.map(NodeIndex::get))?;
                fits_in(node.position, holder)?;
                if matches!(holder, Holder::Grid { .. }) {
                    cell_is_free(&node, nodes().take(usize::from(at)))?;
                }
                ancestors.push(at, Holder::of(&node.kind), base)?;
                self.node(&node)
            };
            one().map_err(|fault| at_place(place, node.id, fault))?;
        }
        Ok(())
    }

    fn node(&self, node: &Node<'_>) -> Checked {
        text(Part::Label, node.label, Limit::Label)?;
        text(Part::Help, node.help, Limit::Help)?;
        Limit::Conditions.check(node.conditions.len())?;
        for condition in node.conditions.iter() {
            self.condition(&condition?)?;
        }
        if self.origin == Origin::Device
            && matches!(node.kind, Kind::SettingsForm | Kind::Canvas { .. })
        {
            return Err(BindingFault::NotFromDevice.into());
        }
        if !matches!(
            node.kind,
            Kind::Tabs
                | Kind::Row
                | Kind::Grid { .. }
                | Kind::Free { .. }
                | Kind::Text { .. }
                | Kind::Unknown(_)
        ) {
            required(Part::Label, node.label, Limit::Label)?;
        }
        let used = node.kind.binding().map(|at| self.used(at)).transpose()?;
        if let Some(used) = &used {
            binds(&node.kind, &used.kind)?;
            let documented = matches!(
                used.kind,
                // the API of the device documents these
                UseKind::Item { .. } | UseKind::Track { .. } | UseKind::Unknown(_)
            );
            if node.help.is_empty() && used.help.is_empty() && !documented {
                return Err(Fault::NoHelp);
            }
        } else if node.help.is_empty() && matches!(node.kind, Kind::Canvas { .. }) {
            return Err(Fault::NoHelp);
        }
        self.kind(&node.kind, used.as_ref().map(|used| &used.kind))
    }

    /// The parts of a kind that its binding doesn't decide.
    fn kind(&self, kind: &Kind<'_>, used: Option<&UseKind<'_>>) -> Checked {
        match kind {
            Kind::Text { text } => required(Part::Text, text, Limit::TextBlock),
            Kind::Reading {
                digits,
                warn_above,
                warn_below,
                ..
            } => {
                if digits.is_some_and(|d| !(1..=9).contains(&d.get())) {
                    return Err(NumberFault::Digits.into());
                }
                self.range(used, *warn_above, *warn_below, None)
                    .or_else(|e| match e {
                        // a warning below 5 V and one above 3 V only means that it always warns
                        Fault::Number(NumberFault::EmptyRange) => Ok(()),
                        e => Err(e),
                    })
            }
            Kind::Field { min, max, step, .. } | Kind::Slider { min, max, step, .. } => {
                self.range(used, *min, *max, *step)
            }
            Kind::Progress { min, max, .. } => self.range(used, *min, *max, None),
            Kind::Choice { options, .. } => self.options(options, used),
            Kind::Chart { span, .. } => self.range(None, None, None, *span),
            Kind::Grid { columns } => {
                Limit::GridColumns.check(usize::from(columns.get()))?;
                filled(columns.get() > 0)
            }
            Kind::Free { width, height } => {
                Limit::FreeSide.check(usize::from(width.get()))?;
                Limit::FreeSide.check(usize::from(height.get()))?;
                filled(width.get() > 0 && height.get() > 0)
            }
            _ => Ok(()),
        }
    }

    /// A range and a step: each number is right, all measure what the value measures, and the range holds something.
    fn range(
        &self,
        used: Option<&UseKind<'_>>,
        min: Option<Number>,
        max: Option<Number>,
        step: Option<Number>,
    ) -> Checked {
        for number in [min, max, step].into_iter().flatten() {
            self.number(number)?;
            self.fits(Value::Number(number), used)?;
        }
        if let (Some(a), Some(b)) = (min, step.or(max)) {
            self.same_quantity(a.unit, b.unit)?;
        }
        if let (Some(a), Some(b)) = (max, step) {
            self.same_quantity(a.unit, b.unit)?;
        }
        if step.is_some_and(|step| step.digits <= 0) {
            return Err(NumberFault::NotPositive.into());
        }
        if let (Some(min), Some(max)) = (min, max) {
            self.same_quantity(min.unit, max.unit)?;
            if self.scale(min)? != self.scale(max)? {
                return Err(NumberFault::OtherScale.into());
            }
            if let (Some(low), Some(high)) = (self.in_si(min)?, self.in_si(max)?)
                && low - high > high.abs() * 1e-12
            {
                return Err(NumberFault::EmptyRange.into());
            }
        }
        Ok(())
    }

    fn options(
        &self,
        options: &RefVec<'_, ChoiceOption<'_>>,
        used: Option<&UseKind<'_>>,
    ) -> Checked {
        Limit::Options.check(options.len())?;
        if options.is_empty() && matches!(used, Some(UseKind::Value { .. })) {
            return Err(Fault::Text(Part::Value, TextFault::Empty));
        }
        for option in options.iter() {
            let option = option?;
            text(Part::Label, option.label, Limit::Label)?;
            self.value(&option.value)?;
            self.fits(option.value, used)?;
        }
        Ok(())
    }

    fn condition(&self, condition: &Condition<'_>) -> Checked {
        required(Part::Why, condition.why, Limit::Help)?;
        let used = self.used(condition.of)?.kind;
        if matches!(
            used,
            UseKind::Device { .. } | UseKind::Table { .. } | UseKind::Call { .. }
        ) {
            return Err(BindingFault::WrongKind.into());
        }
        let value = match &condition.test {
            Comparison::Is(value) | Comparison::IsNot(value) => value.clone(),
            Comparison::Above(number) | Comparison::Below(number) => Value::Number(*number),
            Comparison::Unknown(_) => return Ok(()),
        };
        self.value(&value)?;
        self.fits(value, Some(&used))
    }

    fn value(&self, value: &Value<'_>) -> Checked {
        match value {
            Value::Text(value) => text(Part::Value, value, Limit::Label),
            Value::Number(number) => self.number(*number),
            Value::Missing | Value::Bool(_) | Value::Unknown(_) => Ok(()),
        }
    }

    fn number(&self, number: Number) -> Checked {
        if number.decimals.get() > 9 {
            return Err(NumberFault::Digits.into());
        }
        self.has_unit(number.unit)
    }

    /// Whether a value of the module can hold `value`. What an item or a setting holds is not known here.
    fn fits(&self, value: Value<'_>, used: Option<&UseKind<'_>>) -> Checked {
        let Some(UseKind::Value { holds, unit }) = used else {
            return Ok(());
        };
        match (value, holds) {
            (Value::Number(number), ValueType::Number) => self.same_quantity(number.unit, *unit),
            (Value::Bool(_), ValueType::Bool)
            | (Value::Text(_), ValueType::Text)
            | (Value::Missing | Value::Unknown(_), _)
            | (_, ValueType::Unknown(_)) => Ok(()),
            _ => Err(BindingFault::WrongType.into()),
        }
    }

    /// Fails when two units measure different things. No unit is a plain number.
    fn same_quantity(&self, a: Option<UnitIndex>, b: Option<UnitIndex>) -> Checked {
        if a == b {
            return Ok(());
        }
        let unit = |at: Option<UnitIndex>| at.map(|at| self.unit(at)).transpose();
        let same = match (unit(a)?, unit(b)?) {
            (Some(a), Some(b)) => tree::dim(&b.unit.resolved(self.table))
                .and_then(|dim| a.unit.same_dim(self.table, dim)),
            (Some(a), None) | (None, Some(a)) => a.unit.same_dim(self.table, Dim::ONE),
            (None, None) => Some(true),
        };
        if same == Some(false) {
            Err(NumberFault::OtherQuantity.into())
        } else {
            Ok(())
        }
    }

    /// The scale of a number that has a zero of its own.
    fn scale(&self, number: Number) -> Result<Option<MarkerId<'i>>, Fault> {
        let unit = number.unit.map(|at| self.unit(at)).transpose()?;
        Ok(unit.and_then(|unit| unit.scale))
    }

    /// The number in the SI unit of its dimension, `None` for a unit that is not known.
    fn in_si(&self, number: Number) -> Result<Option<f64>, Fault> {
        let Some(at) = number.unit else {
            return Ok(Some(number.to_f64()));
        };
        let unit = self.unit(at)?;
        let factor = unit
            .prefix
            .magnitude()
            .zip(unit.unit.magnitude(self.table))
            .and_then(|(prefix, unit)| prefix.checked_mul(unit).ok())
            .and_then(|m| m.checked_to_f64());
        Ok(factor.map(|factor| factor * number.to_f64()))
    }

    fn change(&self, change: &Change<'_>) -> Checked {
        match change {
            Change::Value { of, value } => {
                let used = self.used(*of)?.kind;
                if !matches!(used, UseKind::Value { .. }) {
                    return Err(BindingFault::WrongKind.into());
                }
                self.value(value)?;
                self.fits(value.clone(), Some(&used))
            }
            Change::Rows {
                of,
                rows,
                first,
                cells,
            } => {
                let UseKind::Table { columns } = self.used(*of)?.kind else {
                    return Err(BindingFault::WrongKind.into());
                };
                Limit::TableRows.check(usize::from(rows.get()))?;
                let end = lines(cells.len(), columns.len(), first.get());
                if end.is_none_or(|end| end > usize::from(rows.get())) {
                    return Err(Fault::Shape);
                }
                for cell in cells.iter() {
                    self.value(&cell?)?;
                }
                Ok(())
            }
            Change::Off { node, why } => {
                required(Part::Why, why, Limit::Help)?;
                self.find(node).map(|_| ())
            }
            Change::On { node } => self.find(node).map(|_| ()),
            Change::Strip {
                node,
                width,
                height,
                first,
                rgba,
            } => {
                let draws = crate::types::CanvasContent::Picture;
                if self.find(node)?.node.kind != (Kind::Canvas { draws }) {
                    return Err(Fault::NoSuchNode);
                }
                Limit::PictureSide.check(usize::from(width.get()))?;
                Limit::PictureSide.check(usize::from(height.get()))?;
                let line = usize::from(width.get()).saturating_mul(4);
                let end = lines(rgba.len(), line, first.get());
                if end.is_none_or(|end| end > usize::from(height.get())) {
                    return Err(Fault::Shape);
                }
                Ok(())
            }
            Change::Section { .. } | Change::Unknown(_) => Ok(()),
        }
    }

    /// New nodes for a section: they are checked as the others are, in the place of what stood there.
    fn section(
        &self,
        id: &str,
        nodes: &RefVec<'i, Node<'i>>,
        here: impl Fn(Fault) -> PanelError<'i>,
    ) -> Result<(), PanelError<'i>> {
        let section = self.find(id).map_err(&here)?;
        if section.node.kind != Kind::Section {
            return Err(here(Fault::NoSuchNode));
        }
        let stays = self.nodes.left().saturating_sub(section.inside);
        Limit::Nodes
            .check(stays.saturating_add(nodes.len()))
            .map_err(|e| here(e.into()))?;
        let after = section.at.saturating_add(1).saturating_add(section.inside);
        let outside = ids(self.nodes.clone())
            .enumerate()
            .filter(move |(at, _)| *at <= section.at || *at >= after)
            .map(|(_, id)| id);
        self.nodes(
            &|| nodes.iter(),
            |id, at| unique(id, nodes.iter().map(|node| Ok(node?.id)), at),
            &outside,
            section.level,
        )
    }

    /// The node with this id.
    fn find(&self, id: &str) -> Result<Found<'i>, Fault> {
        let mut ancestors = Ancestors::default();
        let mut nodes = self.nodes.clone().enumerate();
        for (at, node) in nodes.by_ref() {
            let node = node?;
            ancestors.back_to(node.parent.map(NodeIndex::get))?;
            let number = u16::try_from(at).map_err(|_e| Fault::NoSuchNode)?;
            ancestors.push(number, Holder::of(&node.kind), 0)?;
            if node.id != id {
                continue;
            }
            // the list is in drawing order: what stands in the node follows it at once
            let level = ancestors.depth;
            let mut inside = 0_usize;
            for (at, node) in nodes {
                let node = node?;
                ancestors.back_to(node.parent.map(NodeIndex::get))?;
                if ancestors.depth < level {
                    break;
                }
                let number = u16::try_from(at).map_err(|_e| Fault::NoSuchNode)?;
                ancestors.push(number, Holder::of(&node.kind), 0)?;
                inside = inside.saturating_add(1);
            }
            return Ok(Found {
                node,
                at,
                level,
                inside,
            });
        }
        Err(Fault::NoSuchNode)
    }

    fn event(&self, event: &Event<'_>) -> Checked {
        let node = self.find(event.node)?.node;
        let used = node
            .kind
            .binding()
            .map(|at| self.used(at))
            .transpose()?
            .ok_or(Fault::NoSuchNode)?
            .kind;
        match (&event.what, &node.kind, &used) {
            (Act::Press, Kind::Button { .. }, UseKind::Call { .. }) | (Act::Unknown(_), _, _) => {
                Ok(())
            }
            (
                Act::Set(value),
                Kind::Field { .. }
                | Kind::Slider { .. }
                | Kind::Switch { .. }
                | Kind::Choice { .. },
                UseKind::Value { .. },
            ) => {
                self.value(value)?;
                self.fits(value.clone(), Some(&used))
            }
            _ => Err(Fault::NoSuchNode),
        }
    }
}

/// A node that was looked for.
struct Found<'i> {
    node: Node<'i>,
    /// Its number.
    at: usize,
    /// Its level, 1 at the top.
    level: usize,
    /// How many nodes stand in it, at any depth.
    inside: usize,
}

/// The line after `len` things from line `first` on, `None` when they are not whole lines of `width`.
fn lines(len: usize, width: usize, first: u16) -> Option<usize> {
    if width == 0 || !len.is_multiple_of(width) {
        return None;
    }
    len.checked_div(width)?.checked_add(usize::from(first))
}

/// Whether a node of this kind can use an entry of that kind.
fn binds(kind: &Kind<'_>, used: &UseKind<'_>) -> Checked {
    let (takes, holds) = match kind {
        Kind::Reading { .. } | Kind::Status { .. } => (
            matches!(
                used,
                UseKind::Item { .. }
                    | UseKind::Track { .. }
                    | UseKind::Setting
                    | UseKind::Value { .. }
            ),
            None,
        ),
        Kind::Progress { .. } => (
            matches!(
                used,
                UseKind::Item { .. }
                    | UseKind::Track { .. }
                    | UseKind::Setting
                    | UseKind::Value { .. }
            ),
            Some(ValueType::Number),
        ),
        Kind::Field { .. } | Kind::Choice { .. } => (sets(used), None),
        Kind::Slider { .. } => (sets(used), Some(ValueType::Number)),
        Kind::Switch { .. } => (sets(used), Some(ValueType::Bool)),
        Kind::Button { .. } => (
            matches!(used, UseKind::Item { .. } | UseKind::Call { .. }),
            None,
        ),
        Kind::Chart { .. } => (
            matches!(used, UseKind::Item { .. } | UseKind::Track { .. }),
            None,
        ),
        Kind::Table { .. } => (
            matches!(
                used,
                UseKind::Item { .. } | UseKind::Track { .. } | UseKind::Table { .. }
            ),
            None,
        ),
        _ => (true, None),
    };
    if !takes && !matches!(used, UseKind::Unknown(_)) {
        return Err(BindingFault::WrongKind.into());
    }
    match (used, holds) {
        (UseKind::Value { holds: has, .. }, Some(needs))
            if *has != needs && !matches!(has, ValueType::Unknown(_)) =>
        {
            Err(BindingFault::WrongType.into())
        }
        _ => Ok(()),
    }
}

/// Whether a control can set an entry of this kind.
fn sets(used: &UseKind<'_>) -> bool {
    matches!(
        used,
        UseKind::Item { .. } | UseKind::Setting | UseKind::Value { .. }
    )
}
