//! [`read`]: text to a panel.

use crate::words::{CONTENTS, EFFECTS, VALUE_TYPES};
use exact_units::units;
use ww_api::shrink_wrap::SerializeShrinkWrapOwned;
use ww_kdl::{Entry, LineError, Node, Reason, Spot, Text, TextLimits, Units, Words};
use ww_panel::check::Place;
use ww_panel::limits::PROGRAM_DESCRIPTION_MAX;
use ww_panel::{
    CanvasContent, ChoiceOptionOwned, ColumnOwned, ComparisonOwned, ConditionOwned, Count, Index,
    KindOwned, Limit, NodeIndex, NodeOwned, Number, Origin, PanelOwned, PanelUnitOwned, Position,
    UnitIndex, UseIndex, UseKindOwned, UseOwned, ValueOwned, ValueType, WORDS, WordsVersion, check,
};

/// The most text one panel may take: comments and spaces add to what is stored.
const TEXT: TextLimits = TextLimits {
    size: exact_units::Bytes::new(4 * PROGRAM_DESCRIPTION_MAX.get()),
    // a panel in a node of depth 6 with a condition is 8 deep
    depth: 16,
};

type Read<T> = Result<T, LineError>;

/// Reads the text of a panel, with the units of `exact_units`, and checks it as a panel from `origin`.
pub fn read(text: &str, origin: Origin) -> Result<PanelOwned, LineError> {
    read_with(text, origin, &Units::si())
}

/// Reads the text of a panel with other units too.
pub fn read_with(text: &str, origin: Origin, units: &Units<'_>) -> Result<PanelOwned, LineError> {
    let text = Text::parse(text, &TEXT)?;
    let mut reader = Reader {
        units,
        panel: PanelOwned {
            id: String::new(),
            title: String::new(),
            help: String::new(),
            words: WORDS,
            nodes: Vec::new(),
            uses: Vec::new(),
            units: Vec::new(),
        },
        node_spots: Vec::new(),
        use_spots: Vec::new(),
        items: Vec::new(),
        item_spots: Vec::new(),
        unit_spots: Vec::new(),
    };
    let root = text.only("panel")?;
    reader.panel(root)?;
    let declared = reader.panel.uses.len();
    reader.use_spots.append(&mut reader.item_spots);
    reader.panel.uses.append(&mut reader.items);
    reader.number_items(declared);

    let bytes = reader
        .panel
        .to_ww_bytes_owned()
        .map_err(|e| root.refuse(ww_panel::check::Fault::Malformed(e)))?;
    check(&bytes, origin, &units::TABLE).map_err(|e| {
        let spot = match e.place {
            Place::Panel | Place::Change(_) => None,
            Place::Node(at) => reader.node_spots.get(usize::from(at.get())),
            Place::Use(at) => reader.use_spots.get(usize::from(at.get())),
            Place::Unit(at) => reader.unit_spots.get(usize::from(at.get())),
        };
        let spot = spot.copied().unwrap_or_else(|| root.spot());
        text.refuse(spot, e.fault)
    })?;
    Ok(reader.panel)
}

struct Reader<'a> {
    units: &'a Units<'a>,
    panel: PanelOwned,
    node_spots: Vec<Spot>,
    use_spots: Vec<Spot>,
    /// Device items in the order they are named. They follow the declared entries once those are all known.
    items: Vec<UseOwned>,
    item_spots: Vec<Spot>,
    unit_spots: Vec<Spot>,
}

/// Until the end an item has a number that counts from the last one down: the declared entries are in one block that
/// may stand anywhere in the panel, and both together keep to one limit.
const ITEMS_FROM: u8 = u8::MAX;

impl Reader<'_> {
    fn panel(&mut self, root: Node<'_>) -> Read<()> {
        let mut words = root.words()?;
        self.panel.id = words.required_argument("id")?.text()?.to_owned();
        self.panel.title = words.required("title")?.text()?.to_owned();
        self.panel.help = text_of(&mut words, "help")?;
        self.panel.words = version(&mut words, "words")?;
        words.finish()?;
        let mut blocks = root.children().filter(|node| node.name() == "uses");
        if let Some(block) = blocks.next() {
            block.words()?.finish()?;
            for entry in block.children() {
                self.used(entry)?;
            }
        }
        if let Some(second) = blocks.next() {
            return Err(second.error(Reason::Twice("uses".to_owned())));
        }
        for node in root.children().filter(|node| node.name() != "uses") {
            self.node(node, None)?;
        }
        Ok(())
    }

    fn used(&mut self, node: Node<'_>) -> Read<()> {
        const KINDS: [&str; 6] = ["device", "track", "setting", "value", "table", "call"];
        node.is_called(&KINDS)?;
        let mut words = node.words()?;
        let id = words.required_argument("id")?.text()?.to_owned();
        if node.name() != "table" {
            node.has_no_children()?;
        }
        let kind = match node.name() {
            "device" => UseKindOwned::Device {
                api: words.required("api")?.text()?.to_owned(),
            },
            "track" => {
                let from = words.required("from")?;
                let (device, path) = self.path(from, from.text()?)?;
                UseKindOwned::Track { device, path }
            }
            "setting" => UseKindOwned::Setting,
            "value" => {
                let holds = words.property("holds");
                UseKindOwned::Value {
                    holds: holds.map_or(Ok(ValueType::Number), |e| e.one_of(&VALUE_TYPES))?,
                    unit: self.unit_of(&mut words)?,
                }
            }
            "table" => UseKindOwned::Table {
                columns: self.columns(node)?,
            },
            _ => UseKindOwned::Call {
                effect: words.required("effect")?.one_of(&EFFECTS)?,
            },
        };
        let help = text_of(&mut words, "help")?;
        words.finish()?;
        self.room_for_use(&node)?;
        self.use_spots.push(node.spot());
        self.panel.uses.push(UseOwned { id, help, kind });
        Ok(())
    }

    /// Fails when the list of used entries is full.
    fn room_for_use(&self, node: &Node<'_>) -> Read<()> {
        let uses = self.panel.uses.len().saturating_add(self.items.len());
        Limit::Uses
            .check(uses.saturating_add(1))
            .map_err(|over| node.refuse(over.to_string()))
    }

    fn columns(&mut self, table: Node<'_>) -> Read<Vec<ColumnOwned>> {
        let mut columns = Vec::new();
        for node in table.children() {
            node.is_called(&["column"])?;
            node.has_no_children()?;
            let mut words = node.words()?;
            columns.push(ColumnOwned {
                id: words.required_argument("id")?.text()?.to_owned(),
                label: text_of(&mut words, "label")?,
                unit: self.unit_of(&mut words)?,
            });
            words.finish()?;
        }
        Ok(columns)
    }

    fn unit_of(&mut self, words: &mut Words<'_>) -> Read<Option<UnitIndex>> {
        match words.property("unit") {
            Some(entry) => self.unit(entry, entry.text()?).map(Some),
            None => Ok(None),
        }
    }

    /// The number of the unit `symbol`, which joins the list when it is new.
    fn unit(&mut self, entry: Entry<'_>, symbol: &str) -> Read<UnitIndex> {
        let known = self.panel.units.iter().position(|u| u.symbol == symbol);
        let at = if let Some(at) = known {
            at
        } else {
            let unit = entry.unit(symbol, self.units)?;
            let at = self.panel.units.len();
            Limit::Units
                .check(at.saturating_add(1))
                .map_err(|over| entry.refuse(over.to_string()))?;
            self.unit_spots.push(entry.spot());
            self.panel.units.push(PanelUnitOwned {
                symbol: unit.symbol,
                prefix: unit.prefix,
                unit: unit.unit,
                scale: unit.scale,
            });
            at
        };
        u8::try_from(at)
            .map(UnitIndex::new)
            .map_err(|e| entry.refuse(e))
    }

    fn number(&mut self, entry: Entry<'_>) -> Read<Number> {
        let quantity = entry.quantity()?;
        Ok(Number {
            digits: quantity.number.digits,
            decimals: Count::new(quantity.number.decimals),
            unit: quantity
                .unit
                .map(|symbol| self.unit(entry, symbol))
                .transpose()?,
        })
    }

    fn number_of(&mut self, words: &mut Words<'_>, name: &'static str) -> Read<Option<Number>> {
        words.property(name).map(|e| self.number(e)).transpose()
    }

    fn value(&mut self, entry: Entry<'_>) -> Read<ValueOwned> {
        Ok(if entry.is_null() {
            ValueOwned::Missing
        } else if entry.is_flag() {
            ValueOwned::Bool(entry.flag()?)
        } else if entry.is_text() {
            ValueOwned::Text(entry.text()?.to_owned())
        } else {
            ValueOwned::Number(self.number(entry)?)
        })
    }

    /// Splits `psu.output.voltage` into the device and the path in it.
    fn path(&self, entry: Entry<'_>, written: &str) -> Read<(Option<UseIndex>, String)> {
        let Some((device, path)) = written.split_once('.') else {
            return Err(entry.wants("the path of a device item, such as \"psu.output.voltage\""));
        };
        let device = if device == "self" {
            None
        } else {
            Some(self.declared(entry, device)?)
        };
        Ok((device, path.to_owned()))
    }

    fn declared(&self, entry: Entry<'_>, id: &str) -> Read<UseIndex> {
        let at = self.panel.uses.iter().position(|u| u.id == id);
        at.and_then(|at| u8::try_from(at).ok())
            .map(UseIndex::new)
            .ok_or_else(|| entry.refuse(format!("`uses` has no entry `{id}` before this")))
    }

    /// What `of`, `to` or `does` names: an entry by its id, or a device item by its path.
    fn binding(&mut self, node: &Node<'_>, entry: Entry<'_>) -> Read<UseIndex> {
        let written = entry.text()?;
        if !written.contains('.') {
            return self.declared(entry, written);
        }
        let (device, path) = self.path(entry, written)?;
        let kind = UseKindOwned::Item { device, path };
        let at = if let Some(at) = self.items.iter().position(|item| item.kind == kind) {
            at
        } else {
            self.room_for_use(node)?;
            self.item_spots.push(entry.spot());
            self.items.push(UseOwned {
                id: String::new(),
                help: String::new(),
                kind,
            });
            self.items.len().saturating_sub(1)
        };
        u8::try_from(at)
            .map(|at| UseIndex::new(ITEMS_FROM.saturating_sub(at)))
            .map_err(|e| entry.refuse(e))
    }

    /// Gives the items the numbers they have after the `declared` entries.
    fn number_items(&mut self, declared: usize) {
        let place = |at: &mut UseIndex| {
            if usize::from(at.get()) >= declared {
                let item = usize::from(ITEMS_FROM.saturating_sub(at.get()));
                let number = u8::try_from(declared.saturating_add(item))
                    .expect("both together passed the limit of 255");
                *at = UseIndex::new(number);
            }
        };
        for node in &mut self.panel.nodes {
            node.conditions.iter_mut().for_each(|c| place(&mut c.of));
            match &mut node.kind {
                KindOwned::Reading { of: at, .. }
                | KindOwned::Progress { of: at, .. }
                | KindOwned::Status { of: at }
                | KindOwned::Chart { of: at, .. }
                | KindOwned::Table { of: at }
                | KindOwned::Field { to: at, .. }
                | KindOwned::Slider { to: at, .. }
                | KindOwned::Switch { to: at }
                | KindOwned::Choice { to: at, .. }
                | KindOwned::Button { does: at } => place(at),
                _ => {}
            }
        }
    }

    fn node(&mut self, node: Node<'_>, parent: Option<NodeIndex>) -> Read<()> {
        const KINDS: [&str; 18] = [
            "section", "tabs", "row", "grid", "free", "text", "reading", "field", "slider",
            "switch", "choice", "button", "progress", "status", "chart", "table", "settings",
            "canvas",
        ];
        node.is_called(&KINDS)?;
        let mut words = node.words()?;
        let id = words.required_argument("id")?.text()?.to_owned();
        let kind = self.kind(&node, &mut words)?;
        let container = crate::write::is_container(&kind);
        let label = text_of(&mut words, if container { "title" } else { "label" })?;
        let help = text_of(&mut words, "help")?;
        let position = position(&node, &mut words)?;
        let needs = version(&mut words, "needs")?;
        words.finish()?;

        let mut conditions = Vec::new();
        let is_choice = matches!(kind, KindOwned::Choice { .. });
        for child in node.children() {
            match child.name() {
                "off-when" => conditions.push(self.condition(child)?),
                "option" if is_choice => {}
                _ if container => {}
                _ => return Err(child.error(Reason::NoChildren)),
            }
        }
        let at = self.panel.nodes.len();
        Limit::Nodes
            .check(at.saturating_add(1))
            .map_err(|over| node.refuse(over.to_string()))?;
        let at = u16::try_from(at).map_err(|e| node.refuse(e))?;
        self.node_spots.push(node.spot());
        self.panel.nodes.push(NodeOwned {
            id,
            parent,
            label,
            help,
            needs,
            conditions,
            position,
            kind,
        });
        if container {
            for child in node.children().filter(|child| child.name() != "off-when") {
                self.node(child, Some(NodeIndex::new(at)))?;
            }
        }
        Ok(())
    }

    fn kind(&mut self, node: &Node<'_>, words: &mut Words<'_>) -> Read<KindOwned> {
        let mut bound = |reader: &mut Self, name| {
            let entry = words.required(name)?;
            reader.binding(node, entry)
        };
        Ok(match node.name() {
            "section" => KindOwned::Section,
            "tabs" => KindOwned::Tabs,
            "row" => KindOwned::Row,
            "grid" => KindOwned::Grid {
                columns: Count::new(words.required("columns")?.whole()?),
            },
            "free" => KindOwned::Free {
                width: Count::new(words.required("area-width")?.whole()?),
                height: Count::new(words.required("area-height")?.whole()?),
            },
            "text" => KindOwned::Text {
                text: words.required("says")?.text()?.to_owned(),
            },
            "reading" => KindOwned::Reading {
                of: bound(self, "of")?,
                digits: words
                    .property("digits")
                    .map(|e| e.whole().map(Count::new))
                    .transpose()?,
                warn_above: self.number_of(words, "warn-above")?,
                warn_below: self.number_of(words, "warn-below")?,
            },
            "field" => KindOwned::Field {
                to: bound(self, "to")?,
                min: self.number_of(words, "min")?,
                max: self.number_of(words, "max")?,
                step: self.number_of(words, "step")?,
            },
            "slider" => KindOwned::Slider {
                to: bound(self, "to")?,
                min: self.number_of(words, "min")?,
                max: self.number_of(words, "max")?,
                step: self.number_of(words, "step")?,
            },
            "switch" => KindOwned::Switch {
                to: bound(self, "to")?,
            },
            "choice" => KindOwned::Choice {
                to: bound(self, "to")?,
                options: self.options(node)?,
            },
            "button" => KindOwned::Button {
                does: bound(self, "does")?,
            },
            "progress" => KindOwned::Progress {
                of: bound(self, "of")?,
                min: self.number_of(words, "min")?,
                max: self.number_of(words, "max")?,
            },
            "status" => KindOwned::Status {
                of: bound(self, "of")?,
            },
            "chart" => KindOwned::Chart {
                of: bound(self, "of")?,
                span: self.number_of(words, "span")?,
            },
            "table" => KindOwned::Table {
                of: bound(self, "of")?,
            },
            "settings" => KindOwned::SettingsForm,
            _ => KindOwned::Canvas {
                draws: words
                    .required("draws")?
                    .one_of::<CanvasContent>(&CONTENTS)?,
            },
        })
    }

    fn options(&mut self, choice: &Node<'_>) -> Read<Vec<ChoiceOptionOwned>> {
        let mut options = Vec::new();
        for node in choice.children().filter(|node| node.name() == "option") {
            node.has_no_children()?;
            let mut words = node.words()?;
            let value = words.required_argument("value")?;
            options.push(ChoiceOptionOwned {
                value: self.value(value)?,
                label: text_of(&mut words, "label")?,
            });
            words.finish()?;
        }
        Ok(options)
    }

    fn condition(&mut self, node: Node<'_>) -> Read<ConditionOwned> {
        node.has_no_children()?;
        let mut words = node.words()?;
        let of = words.required_argument("item")?;
        let of = self.binding(&node, of)?;
        let mut tests = Vec::new();
        if let Some(entry) = words.property("is") {
            tests.push(ComparisonOwned::Is(self.value(entry)?));
        }
        if let Some(entry) = words.property("is-not") {
            tests.push(ComparisonOwned::IsNot(self.value(entry)?));
        }
        if let Some(entry) = words.property("above") {
            tests.push(ComparisonOwned::Above(self.number(entry)?));
        }
        if let Some(entry) = words.property("below") {
            tests.push(ComparisonOwned::Below(self.number(entry)?));
        }
        let why = words.required("why")?.text()?.to_owned();
        words.finish()?;
        let one = "it needs one of `is`, `is-not`, `above` and `below`";
        match (tests.pop(), tests.is_empty()) {
            (Some(test), true) => Ok(ConditionOwned { of, test, why }),
            _ => Err(node.refuse(one)),
        }
    }
}

/// The place of a node, from the words that a child of a grid or of a free area has. Which of them its container
/// takes is for the check.
fn position(node: &Node<'_>, words: &mut Words<'_>) -> Read<Option<Position>> {
    let column = words.property("column");
    let row = words.property("row");
    let span = words.property("column-span");
    let row_span = words.property("row-span");
    let (x, y) = (words.property("x"), words.property("y"));
    let (width, height) = (words.property("width"), words.property("height"));
    let missing = |name| node.error(Reason::Missing(name));
    let has_cell = [column, row, span, row_span].iter().any(Option::is_some);
    let has_points = [x, y, width, height].iter().any(Option::is_some);
    match (has_cell, has_points) {
        (false, false) => Ok(None),
        (true, true) => {
            Err(node.refuse("a part has a cell of a grid or a place in points, not both"))
        }
        (true, false) => Ok(Some(Position::Cell {
            column: Index::new(from_one(column.ok_or_else(|| missing("column"))?)?),
            row: Index::new(from_one(row.ok_or_else(|| missing("row"))?)?),
            columns: Count::new(span.map_or(Ok(1), |e| e.whole())?),
            rows: Count::new(row_span.map_or(Ok(1), |e| e.whole())?),
        })),
        (false, true) => Ok(Some(Position::Points {
            x: Count::new(x.ok_or_else(|| missing("x"))?.whole()?),
            y: Count::new(y.ok_or_else(|| missing("y"))?.whole()?),
            width: Count::new(width.ok_or_else(|| missing("width"))?.whole()?),
            height: Count::new(height.ok_or_else(|| missing("height"))?.whole()?),
        })),
    }
}

/// A number that counts from 1 in the text, as one that counts from 0.
fn from_one<T: TryFrom<i128>>(entry: Entry<'_>) -> Read<T> {
    entry
        .whole::<u16>()?
        .checked_sub(1)
        .and_then(|n| T::try_from(n.into()).ok())
        .ok_or_else(|| entry.wants("a number from 1 on"))
}

fn text_of(words: &mut Words<'_>, name: &'static str) -> Read<String> {
    let text = words.property(name).map(|e| e.text()).transpose()?;
    Ok(text.unwrap_or_default().to_owned())
}

/// A version of the words: 1 when it is not there, refused when it is newer than this crate.
fn version(words: &mut Words<'_>, name: &'static str) -> Read<WordsVersion> {
    let Some(entry) = words.property(name) else {
        return Ok(WordsVersion(1));
    };
    let version = WordsVersion(entry.whole()?);
    if version > WORDS {
        let known = WORDS.0;
        return Err(entry.refuse(format!("this version knows the words up to {known}")));
    }
    if version.0 == 0 {
        return Err(entry.wants("a version from 1 on"));
    }
    Ok(version)
}
