//! Writing: a [`Writer`] that lays a document out, one node a line.

use crate::number::Decimal;
use std::fmt::Write;

/// A value as it is written.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Shown<'a> {
    /// An id or another word: without quotation marks where KDL allows it.
    Word(&'a str),
    /// A text, always in quotation marks.
    Text(&'a str),
    /// A number with the unit before it.
    Number(Decimal, Option<&'a str>),
    /// A whole number.
    Whole(u32),
    /// `#true` or `#false`.
    Flag(bool),
    /// `#null`.
    Null,
}

/// Writes a document node by node. The caller closes what it opens.
#[derive(Default)]
pub struct Writer {
    out: String,
    depth: usize,
}

impl Writer {
    /// An empty document.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a line with the name of a node.
    pub fn node(&mut self, name: &str) -> &mut Self {
        for _ in 0..self.depth {
            self.out.push_str("    ");
        }
        self.out.push_str(name);
        self
    }

    /// Adds an argument.
    pub fn argument(&mut self, value: Shown<'_>) -> &mut Self {
        self.out.push(' ');
        self.value(value);
        self
    }

    /// Adds a property.
    pub fn property(&mut self, name: &str, value: Shown<'_>) -> &mut Self {
        self.out.push(' ');
        self.out.push_str(name);
        self.out.push('=');
        self.value(value);
        self
    }

    /// Adds a property with a text, unless the text is empty.
    pub fn text(&mut self, name: &str, text: &str) -> &mut Self {
        if text.is_empty() {
            self
        } else {
            self.property(name, Shown::Text(text))
        }
    }

    /// Ends the line of a node with nothing in it.
    pub fn end(&mut self) {
        self.out.push('\n');
    }

    /// Ends the line of a node; the next ones stand in it.
    pub fn open(&mut self) {
        self.out.push_str(" {\n");
        self.depth = self.depth.saturating_add(1);
    }

    /// Closes the node that was opened last.
    pub fn close(&mut self) {
        self.depth = self.depth.saturating_sub(1);
        self.node("}");
        self.end();
    }

    /// The document.
    #[must_use]
    pub fn finish(self) -> String {
        self.out
    }

    fn value(&mut self, value: Shown<'_>) {
        match value {
            Shown::Word(word) if is_bare(word) => self.out.push_str(word),
            Shown::Word(text) | Shown::Text(text) => self.quoted(text),
            Shown::Number(number, unit) => {
                if let Some(unit) = unit {
                    self.out.push('(');
                    self.value(Shown::Word(unit));
                    self.out.push(')');
                }
                self.display(number);
            }
            Shown::Whole(number) => self.display(number),
            Shown::Flag(true) => self.out.push_str("#true"),
            Shown::Flag(false) => self.out.push_str("#false"),
            Shown::Null => self.out.push_str("#null"),
        }
    }

    fn display(&mut self, value: impl std::fmt::Display) {
        write!(self.out, "{value}").expect("a String takes everything");
    }

    fn quoted(&mut self, text: &str) {
        self.out.push('"');
        for c in text.chars() {
            match c {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                // characters that KDL doesn't allow as they are, and the line ends it knows besides `\n`
                c if c.is_control()
                    || matches!(c, '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
                    || matches!(c, '\u{2066}'..='\u{2069}' | '\u{feff}') =>
                {
                    self.display(format_args!("\\u{{{:x}}}", u32::from(c)));
                }
                c => self.out.push(c),
            }
        }
        self.out.push('"');
    }
}

/// Whether KDL reads `word` as a text without quotation marks. Narrower than KDL allows.
fn is_bare(word: &str) -> bool {
    let starts = word.starts_with(|c: char| c.is_alphabetic() || matches!(c, '_' | '°' | '%'));
    let rest = word
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '°' | '%' | '·'));
    let taken = matches!(word, "true" | "false" | "null" | "inf" | "nan");
    starts && rest && !taken
}
