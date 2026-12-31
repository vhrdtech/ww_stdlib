//! Reading: a [`Text`], its [`Node`]s, and the [`Words`] of each.

use crate::error::{LineError, Reason};
use crate::number::{Decimal, Quantity, Unit, Units};
use exact_units::Count;
use kdl::{KdlDocument, KdlEntry, KdlNode, KdlValue};
use std::error::Error;

exact_units::unit! {
    /// One `{ .. }` or one comment `/* .. */` of a text.
    pub struct Block = "block" (long "block" plural "blocks"), base;
}

/// How much a text may hold. Text above a limit is refused before it is parsed.
#[derive(Copy, Clone, Debug)]
pub struct TextLimits {
    /// Bytes of the whole text.
    pub size: exact_units::Bytes<u32>,
    /// Nodes that stand in each other. Comments that stand in each other are counted the same way.
    pub depth: u8,
}

/// Blocks and comments that one text may open. It bounds the stack that a broken text can take.
pub const BLOCKS_MAX: Count<Block, u16> = Count::new(4096);

fn parse(text: &str) -> Result<KdlDocument, LineError> {
    KdlDocument::parse_v2(text).map_err(|e| {
        // the first problem is the one to fix: the others often follow from it
        let first = e.diagnostics.iter().min_by_key(|d| d.span.offset());
        let offset = first.map_or(0, |d| d.span.offset());
        let message = first
            .and_then(|d| d.message.clone())
            .unwrap_or_else(|| e.to_string());
        LineError::at(text, offset, Reason::Syntax(message))
    })
}

/// A place in a text, to report an error there later.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Spot(usize);

/// A document that was parsed.
pub struct Text<'t> {
    text: &'t str,
    document: KdlDocument,
}

impl<'t> Text<'t> {
    /// Parses KDL 2.0.
    pub fn parse(text: &'t str, limits: &TextLimits) -> Result<Self, LineError> {
        if u32::try_from(text.len()).is_ok_and(|len| len > limits.size.get())
            || u32::try_from(text.len()).is_err()
        {
            let max = limits.size.get();
            let what = "bytes in the text";
            return Err(LineError::at(text, 0, Reason::OverLimit { what, max }));
        }
        let blocks = crate::depth::blocks(text, limits)?;
        let document = crate::depth::with_room(blocks, || parse(text))?;
        Ok(Self { text, document })
    }

    /// The nodes at the top.
    pub fn nodes(&self) -> impl Iterator<Item = Node<'_>> {
        let text = self.text;
        self.document
            .nodes()
            .iter()
            .map(move |node| Node { text, node })
    }

    /// The only node of the document, which has to be called `name`.
    pub fn only(&self, name: &'static str) -> Result<Node<'_>, LineError> {
        let mut nodes = self.nodes();
        let first = nodes
            .next()
            .ok_or_else(|| self.error(Spot(0), Reason::Missing(name)))?;
        first.is_called(&[name])?;
        match nodes.next() {
            Some(second) => Err(second.error(Reason::UnknownWord {
                word: second.name().to_owned(),
                known: Vec::new(),
            })),
            None => Ok(first),
        }
    }

    /// An error at a place that was kept.
    #[must_use]
    pub fn error(&self, spot: Spot, reason: Reason) -> LineError {
        LineError::at(self.text, spot.0, reason)
    }

    /// An error of the document's own rules at a place that was kept.
    #[must_use]
    pub fn refuse(&self, spot: Spot, why: impl Into<Box<dyn Error + Send + Sync>>) -> LineError {
        self.error(spot, Reason::Document(why.into()))
    }
}

/// One node of a document.
#[derive(Copy, Clone)]
pub struct Node<'t> {
    text: &'t str,
    node: &'t KdlNode,
}

impl<'t> Node<'t> {
    /// The word it starts with.
    #[must_use]
    pub fn name(&self) -> &'t str {
        self.node.name().value()
    }

    /// Where it starts.
    #[must_use]
    pub fn spot(&self) -> Spot {
        Spot(self.node.name().span().offset())
    }

    /// An error at the node.
    #[must_use]
    pub fn error(&self, reason: Reason) -> LineError {
        LineError::at(self.text, self.spot().0, reason)
    }

    /// An error of the document's own rules at the node.
    #[must_use]
    pub fn refuse(&self, why: impl Into<Box<dyn Error + Send + Sync>>) -> LineError {
        self.error(Reason::Document(why.into()))
    }

    /// Fails when the node has another name than one of `known`.
    pub fn is_called(&self, known: &[&'static str]) -> Result<(), LineError> {
        if let Some(ty) = self.node.ty() {
            let (word, known) = (format!("({})", ty.value()), Vec::new());
            return Err(self.error(Reason::UnknownWord { word, known }));
        }
        if known.contains(&self.name()) {
            Ok(())
        } else {
            Err(self.error(Reason::UnknownWord {
                word: self.name().to_owned(),
                known: known.to_vec(),
            }))
        }
    }

    /// The nodes that stand in it.
    pub fn children(&self) -> impl Iterator<Item = Node<'t>> + use<'t> {
        let text = self.text;
        self.node
            .iter_children()
            .map(move |node| Node { text, node })
    }

    /// Fails when anything stands in it.
    pub fn has_no_children(&self) -> Result<(), LineError> {
        match self.children().next() {
            Some(child) => Err(child.error(Reason::NoChildren)),
            None => Ok(()),
        }
    }

    /// Its arguments and properties. A property that stands there twice is an error.
    pub fn words(&self) -> Result<Words<'t>, LineError> {
        let entries = self.node.entries();
        for (at, entry) in entries.iter().enumerate() {
            let Some(name) = entry.name() else { continue };
            let before = entries.iter().take(at);
            if before
                .filter_map(KdlEntry::name)
                .any(|n| n.value() == name.value())
            {
                let reason = Reason::Twice(name.value().to_owned());
                return Err(LineError::at(self.text, name.span().offset(), reason));
            }
        }
        Ok(Words {
            node: *self,
            asked: Vec::new(),
            arguments: 0,
        })
    }
}

/// The arguments and properties of a node, asked for one by one.
pub struct Words<'t> {
    node: Node<'t>,
    /// The properties asked for so far.
    asked: Vec<&'static str>,
    /// How many arguments were taken.
    arguments: usize,
}

impl<'t> Words<'t> {
    /// The next argument, called `name` in errors.
    pub fn argument(&mut self, name: &'static str) -> Option<Entry<'t>> {
        let mut arguments = self
            .node
            .node
            .entries()
            .iter()
            .filter(|e| e.name().is_none());
        let entry = arguments.nth(self.arguments)?;
        self.arguments = self.arguments.saturating_add(1);
        Some(self.entry(name, entry))
    }

    /// The property `name`.
    pub fn property(&mut self, name: &'static str) -> Option<Entry<'t>> {
        self.asked.push(name);
        let mut entries = self.node.node.entries().iter();
        let entry = entries.find(|e| e.name().is_some_and(|n| n.value() == name))?;
        Some(self.entry(name, entry))
    }

    /// The next argument, which has to be there.
    pub fn required_argument(&mut self, name: &'static str) -> Result<Entry<'t>, LineError> {
        self.argument(name)
            .ok_or_else(|| self.node.error(Reason::Missing(name)))
    }

    /// The property `name`, which has to be there.
    pub fn required(&mut self, name: &'static str) -> Result<Entry<'t>, LineError> {
        self.property(name)
            .ok_or_else(|| self.node.error(Reason::Missing(name)))
    }

    /// Fails when the node has a word that nobody asked for.
    pub fn finish(self) -> Result<(), LineError> {
        let mut arguments = 0_usize;
        for entry in self.node.node.entries() {
            let word = match entry.name() {
                Some(name) if self.asked.contains(&name.value()) => continue,
                Some(name) => name.value().to_owned(),
                None => {
                    arguments = arguments.saturating_add(1);
                    if arguments <= self.arguments {
                        continue;
                    }
                    entry.value().to_string()
                }
            };
            let known = self.asked;
            let offset = start(entry);
            return Err(LineError::at(
                self.node.text,
                offset,
                Reason::UnknownWord { word, known },
            ));
        }
        Ok(())
    }

    fn entry(&self, name: &'static str, entry: &'t KdlEntry) -> Entry<'t> {
        Entry {
            text: self.node.text,
            name,
            entry,
        }
    }
}

/// Where an argument or property starts.
fn start(entry: &KdlEntry) -> usize {
    entry
        .name()
        .map_or_else(|| entry.span().offset(), |name| name.span().offset())
}

/// The value of an argument or a property.
#[derive(Copy, Clone)]
pub struct Entry<'t> {
    text: &'t str,
    name: &'static str,
    entry: &'t KdlEntry,
}

impl<'t> Entry<'t> {
    /// Where it starts.
    #[must_use]
    pub fn spot(&self) -> Spot {
        Spot(start(self.entry))
    }

    /// An error at the value.
    #[must_use]
    pub fn error(&self, reason: Reason) -> LineError {
        LineError::at(self.text, self.spot().0, reason)
    }

    /// An error of the document's own rules at the value.
    #[must_use]
    pub fn refuse(&self, why: impl Into<Box<dyn Error + Send + Sync>>) -> LineError {
        self.error(Reason::Document(why.into()))
    }

    /// An error that says what the word takes.
    #[must_use]
    pub fn wants(&self, wants: &'static str) -> LineError {
        let word = self.name;
        self.error(Reason::Wants { word, wants })
    }

    /// The value, and an error for a unit before anything but a number.
    fn plain(&self, wants: &'static str) -> Result<&'t KdlValue, LineError> {
        match self.entry.ty() {
            Some(_) => Err(self.wants(wants)),
            None => Ok(self.entry.value()),
        }
    }

    /// The value as text.
    pub fn text(&self) -> Result<&'t str, LineError> {
        let wants = "a text";
        self.plain(wants)?
            .as_string()
            .ok_or_else(|| self.wants(wants))
    }

    /// The value as `#true` or `#false`.
    pub fn flag(&self) -> Result<bool, LineError> {
        let wants = "#true or #false";
        self.plain(wants)?
            .as_bool()
            .ok_or_else(|| self.wants(wants))
    }

    /// The value as a whole number from 0 on, without a unit.
    pub fn whole<T: TryFrom<i128>>(&self) -> Result<T, LineError> {
        let wants = "a whole number that is not too large";
        self.plain(wants)?
            .as_integer()
            .and_then(|n| T::try_from(n).ok())
            .ok_or_else(|| self.wants(wants))
    }

    /// The value as one of a few words, with what each stands for.
    pub fn one_of<T: Copy>(&self, words: &[(&'static str, T)]) -> Result<T, LineError> {
        let text = self.text()?;
        let found = words.iter().find(|(word, _)| *word == text);
        found.map(|(_, meaning)| *meaning).ok_or_else(|| {
            self.error(Reason::UnknownWord {
                word: text.to_owned(),
                known: words.iter().map(|(word, _)| *word).collect(),
            })
        })
    }

    /// Whether the value is `#null`.
    #[must_use]
    pub fn is_null(&self) -> bool {
        self.entry.value().is_null()
    }

    /// Whether the value is `#true` or `#false`.
    #[must_use]
    pub fn is_flag(&self) -> bool {
        self.entry.value().is_bool()
    }

    /// Whether the value is a text.
    #[must_use]
    pub fn is_text(&self) -> bool {
        self.entry.value().is_string()
    }

    /// The value as a number, with the unit before it.
    pub fn quantity(&self) -> Result<Quantity<'t>, LineError> {
        let wants = "a decimal number of at most 9 digits, such as 24 or (V)2.5";
        if !matches!(
            self.entry.value(),
            KdlValue::Integer(_) | KdlValue::Float(_)
        ) {
            return Err(self.wants(wants));
        }
        let written = self.entry.format().map(|format| format.value_repr.as_str());
        let number = written
            .and_then(Decimal::parse)
            .ok_or_else(|| self.wants(wants))?;
        Ok(Quantity {
            number,
            unit: self.entry.ty().map(kdl::KdlIdentifier::value),
        })
    }

    /// Reads the unit `symbol`, with an error at this value.
    pub fn unit(&self, symbol: &str, units: &Units<'_>) -> Result<Unit, LineError> {
        units.read(symbol).map_err(|problem| {
            self.error(Reason::Unit {
                symbol: symbol.to_owned(),
                problem,
            })
        })
    }

    /// The value in the unit `U`, converted exactly.
    pub fn exact<U: exact_units::Unit>(
        &self,
        units: &Units<'_>,
    ) -> Result<exact_units::Exact<U>, LineError> {
        let quantity = self.quantity()?;
        units.exact(quantity).map_err(|problem| {
            self.error(Reason::Unit {
                symbol: quantity.unit.unwrap_or_default().to_owned(),
                problem,
            })
        })
    }
}
