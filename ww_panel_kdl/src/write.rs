//! [`write()`]: a panel to its text.

use crate::words::{CONTENTS, EFFECTS, VALUE_TYPES, word_for};
use ww_kdl::{Decimal, Shown, Writer};
use ww_panel::{
    ComparisonOwned, KindOwned, NodeIndex, NodeOwned, Number, PanelOwned, Position, UnitIndex,
    UseIndex, UseKindOwned, UseOwned, ValueOwned, ValueType, WordsVersion,
};

/// Why a panel has no text.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WriteError {
    /// It has something that a newer version added.
    #[error("`{0}` has a part that only a newer version knows")]
    Newer(String),
    /// It uses an entry or a unit that it doesn't list.
    #[error("`{0}` uses an entry or a unit that the panel doesn't list")]
    NotListed(String),
    /// Its nodes are not in the order of a tree.
    #[error("`{0}` doesn't follow the container it stands in")]
    Order(String),
}

/// Writes a panel as text. [`read`](crate::read()) gives the same panel back, with its units and device items in the
/// order that the text names them.
pub fn write(panel: &PanelOwned) -> Result<String, WriteError> {
    let mut out = Out {
        panel,
        w: Writer::new(),
    };
    out.w
        .node("panel")
        .argument(Shown::Word(&panel.id))
        .property("title", Shown::Text(&panel.title))
        .text("help", &panel.help)
        .property("words", Shown::Whole(panel.words.0.into()));
    out.w.open();
    if panel.uses.iter().any(is_declared) {
        out.w.node("uses");
        out.w.open();
        for entry in panel.uses.iter().filter(|entry| is_declared(entry)) {
            out.used(entry).map_err(|e| e.of(&entry.id))?;
        }
        out.w.close();
    }
    // the containers that are open, from the outside in
    let mut open: Vec<u16> = Vec::new();
    for (at, node) in (0..=u16::MAX).zip(&panel.nodes) {
        let parent = node.parent.map(NodeIndex::get);
        while open.last().copied() != parent {
            if open.pop().is_none() {
                return Err(WriteError::Order(node.id.clone()));
            }
            out.w.close();
        }
        if out.node(node).map_err(|e| e.of(&node.id))? {
            open.push(at);
        }
    }
    for _ in open {
        out.w.close();
    }
    out.w.close();
    Ok(out.w.finish())
}

/// Device items stand where they are used.
fn is_declared(entry: &UseOwned) -> bool {
    !matches!(entry.kind, UseKindOwned::Item { .. })
}

/// Why a part has no text, before its id is known.
enum Why {
    Newer,
    NotListed,
}

impl Why {
    fn of(self, id: &str) -> WriteError {
        match self {
            Self::Newer => WriteError::Newer(id.to_owned()),
            Self::NotListed => WriteError::NotListed(id.to_owned()),
        }
    }
}

struct Out<'a> {
    panel: &'a PanelOwned,
    w: Writer,
}

impl<'a> Out<'a> {
    fn used(&mut self, entry: &UseOwned) -> Result<(), Why> {
        let name = match &entry.kind {
            UseKindOwned::Device { .. } => "device",
            UseKindOwned::Track { .. } => "track",
            UseKindOwned::Setting => "setting",
            UseKindOwned::Value { .. } => "value",
            UseKindOwned::Table { .. } => "table",
            UseKindOwned::Call { .. } => "call",
            UseKindOwned::Item { .. } | UseKindOwned::Unknown(_) => return Err(Why::Newer),
        };
        self.w.node(name).argument(Shown::Word(&entry.id));
        match &entry.kind {
            UseKindOwned::Device { api } => {
                self.w.property("api", Shown::Text(api));
            }
            UseKindOwned::Track { device, path } => {
                let path = self.path(*device, path)?;
                self.w.property("from", Shown::Text(&path));
            }
            UseKindOwned::Value { holds, unit } => {
                if *holds != ValueType::Number {
                    let word = word_for(&VALUE_TYPES, holds).ok_or(Why::Newer)?;
                    self.w.property("holds", Shown::Word(word));
                }
                self.unit_property(*unit)?;
            }
            UseKindOwned::Call { effect } => {
                let word = word_for(&EFFECTS, effect).ok_or(Why::Newer)?;
                self.w.property("effect", Shown::Word(word));
            }
            _ => {}
        }
        self.w.text("help", &entry.help);
        match &entry.kind {
            UseKindOwned::Table { columns } if !columns.is_empty() => {
                self.w.open();
                for column in columns {
                    self.w
                        .node("column")
                        .argument(Shown::Word(&column.id))
                        .text("label", &column.label);
                    self.unit_property(column.unit)?;
                    self.w.end();
                }
                self.w.close();
            }
            _ => self.w.end(),
        }
        Ok(())
    }

    fn unit(&self, at: UnitIndex) -> Result<&'a str, Why> {
        let unit = self.panel.units.get(usize::from(at.get()));
        unit.map(|u| u.symbol.as_str()).ok_or(Why::NotListed)
    }

    fn unit_property(&mut self, at: Option<UnitIndex>) -> Result<(), Why> {
        if let Some(at) = at {
            let unit = self.unit(at)?;
            self.w.property("unit", Shown::Word(unit));
        }
        Ok(())
    }

    fn path(&self, device: Option<UseIndex>, path: &str) -> Result<String, Why> {
        let device = match device {
            Some(at) => &self.entry(at)?.id,
            None => "self",
        };
        Ok(format!("{device}.{path}"))
    }

    fn entry(&self, at: UseIndex) -> Result<&'a UseOwned, Why> {
        self.panel
            .uses
            .get(usize::from(at.get()))
            .ok_or(Why::NotListed)
    }

    /// Adds what a part uses, as a property or as an argument.
    fn binding(&mut self, name: Option<&str>, at: UseIndex) -> Result<(), Why> {
        let entry = self.entry(at)?;
        let path;
        let shown = match &entry.kind {
            UseKindOwned::Item { device, path: item } => {
                path = self.path(*device, item)?;
                Shown::Text(&path)
            }
            _ => Shown::Word(&entry.id),
        };
        match name {
            Some(name) => self.w.property(name, shown),
            None => self.w.argument(shown),
        };
        Ok(())
    }

    fn shown(&self, number: Number) -> Result<Shown<'a>, Why> {
        let decimal = Decimal {
            digits: number.digits,
            decimals: number.decimals.get(),
        };
        let unit = number.unit.map(|at| self.unit(at)).transpose()?;
        Ok(Shown::Number(decimal, unit))
    }

    fn number(&mut self, name: &str, number: Option<Number>) -> Result<(), Why> {
        if let Some(number) = number {
            let shown = self.shown(number)?;
            self.w.property(name, shown);
        }
        Ok(())
    }

    fn value<'v>(&self, value: &'v ValueOwned) -> Result<Shown<'v>, Why>
    where
        'a: 'v,
    {
        Ok(match value {
            ValueOwned::Missing => Shown::Null,
            ValueOwned::Bool(on) => Shown::Flag(*on),
            ValueOwned::Number(number) => self.shown(*number)?,
            ValueOwned::Text(text) => Shown::Text(text),
            ValueOwned::Unknown(_) => return Err(Why::Newer),
        })
    }

    /// Writes a node, and says whether it is a container that is open now.
    fn node(&mut self, node: &NodeOwned) -> Result<bool, Why> {
        let (name, binding) = name_of(&node.kind).ok_or(Why::Newer)?;
        self.w.node(name).argument(Shown::Word(&node.id));
        if let Some((name, at)) = binding {
            self.binding(Some(name), at)?;
        }
        match &node.kind {
            KindOwned::Grid { columns } => {
                self.w
                    .property("columns", Shown::Whole(columns.get().into()));
            }
            KindOwned::Free { width, height } => {
                self.w
                    .property("area-width", Shown::Whole(width.get().into()))
                    .property("area-height", Shown::Whole(height.get().into()));
            }
            KindOwned::Chart { span, .. } => self.number("span", *span)?,
            KindOwned::Canvas { draws } => {
                let word = word_for(&CONTENTS, draws).ok_or(Why::Newer)?;
                self.w.property("draws", Shown::Word(word));
            }
            _ => {}
        }
        let container = is_container(&node.kind);
        self.w
            .text(if container { "title" } else { "label" }, &node.label)
            .text("help", &node.help);
        self.rest(&node.kind)?;
        self.position(node.position)?;
        if node.needs != WordsVersion(1) {
            self.w.property("needs", Shown::Whole(node.needs.0.into()));
        }
        let options = match &node.kind {
            KindOwned::Choice { options, .. } => options.as_slice(),
            _ => &[],
        };
        if !container && node.conditions.is_empty() && options.is_empty() {
            self.w.end();
            return Ok(false);
        }
        self.w.open();
        for condition in &node.conditions {
            self.w.node("off-when");
            self.binding(None, condition.of)?;
            let (name, value) = match &condition.test {
                ComparisonOwned::Is(value) => ("is", self.value(value)?),
                ComparisonOwned::IsNot(value) => ("is-not", self.value(value)?),
                ComparisonOwned::Above(number) => ("above", self.shown(*number)?),
                ComparisonOwned::Below(number) => ("below", self.shown(*number)?),
                ComparisonOwned::Unknown(_) => return Err(Why::Newer),
            };
            self.w
                .property(name, value)
                .property("why", Shown::Text(&condition.why))
                .end();
        }
        for option in options {
            let value = self.value(&option.value)?;
            self.w
                .node("option")
                .argument(value)
                .text("label", &option.label)
                .end();
        }
        if !container {
            self.w.close();
        }
        Ok(container)
    }

    /// The words of a kind that follow its label.
    fn rest(&mut self, kind: &KindOwned) -> Result<(), Why> {
        match kind {
            KindOwned::Text { text } => {
                self.w.property("says", Shown::Text(text));
            }
            KindOwned::Reading {
                digits,
                warn_above,
                warn_below,
                ..
            } => {
                if let Some(digits) = digits {
                    self.w.property("digits", Shown::Whole(digits.get().into()));
                }
                self.number("warn-above", *warn_above)?;
                self.number("warn-below", *warn_below)?;
            }
            KindOwned::Field { min, max, step, .. } | KindOwned::Slider { min, max, step, .. } => {
                self.number("min", *min)?;
                self.number("max", *max)?;
                self.number("step", *step)?;
            }
            KindOwned::Progress { min, max, .. } => {
                self.number("min", *min)?;
                self.number("max", *max)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn position(&mut self, position: Option<Position>) -> Result<(), Why> {
        match position {
            None => {}
            Some(Position::Cell {
                column,
                row,
                columns,
                rows,
            }) => {
                let from_one = |n: u32| Shown::Whole(n.saturating_add(1));
                self.w
                    .property("column", from_one(column.get().into()))
                    .property("row", from_one(row.get().into()));
                if columns.get() != 1 {
                    self.w
                        .property("column-span", Shown::Whole(columns.get().into()));
                }
                if rows.get() != 1 {
                    self.w.property("row-span", Shown::Whole(rows.get().into()));
                }
            }
            Some(Position::Points {
                x,
                y,
                width,
                height,
            }) => {
                self.w
                    .property("x", Shown::Whole(x.get().into()))
                    .property("y", Shown::Whole(y.get().into()))
                    .property("width", Shown::Whole(width.get().into()))
                    .property("height", Shown::Whole(height.get().into()));
            }
            Some(Position::Unknown(_)) => return Err(Why::Newer),
        }
        Ok(())
    }
}

/// The word of a kind, and the property that names what it uses. `None` for a kind of a newer version.
fn name_of(kind: &KindOwned) -> Option<(&'static str, Option<(&'static str, UseIndex)>)> {
    Some(match kind {
        KindOwned::Section => ("section", None),
        KindOwned::Tabs => ("tabs", None),
        KindOwned::Row => ("row", None),
        KindOwned::Grid { .. } => ("grid", None),
        KindOwned::Free { .. } => ("free", None),
        KindOwned::Text { .. } => ("text", None),
        KindOwned::Reading { of, .. } => ("reading", Some(("of", *of))),
        KindOwned::Field { to, .. } => ("field", Some(("to", *to))),
        KindOwned::Slider { to, .. } => ("slider", Some(("to", *to))),
        KindOwned::Switch { to } => ("switch", Some(("to", *to))),
        KindOwned::Choice { to, .. } => ("choice", Some(("to", *to))),
        KindOwned::Button { does } => ("button", Some(("does", *does))),
        KindOwned::Progress { of, .. } => ("progress", Some(("of", *of))),
        KindOwned::Status { of } => ("status", Some(("of", *of))),
        KindOwned::Chart { of, .. } => ("chart", Some(("of", *of))),
        KindOwned::Table { of } => ("table", Some(("of", *of))),
        KindOwned::SettingsForm => ("settings", None),
        KindOwned::Canvas { .. } => ("canvas", None),
        KindOwned::Unknown(_) => return None,
    })
}

pub(crate) fn is_container(kind: &KindOwned) -> bool {
    matches!(
        kind,
        KindOwned::Section
            | KindOwned::Tabs
            | KindOwned::Row
            | KindOwned::Grid { .. }
            | KindOwned::Free { .. }
    )
}
