//! [`LineError`]: what is wrong with a document, and where.

use crate::number::UnitProblem;
use exact_units::{Index, IndexFrom1};
use std::error::Error;
use std::fmt;

exact_units::unit! {
    /// One line of a text.
    pub struct TextLine = "line" (long "line"), base;
    /// One character of a line.
    pub struct TextColumn = "column" (long "column"), base;
}

/// The number of a line, from 1.
pub type LineNumber = IndexFrom1<TextLine, u32>;
/// The number of a character in its line, from 1.
pub type ColumnNumber = IndexFrom1<TextColumn, u32>;

/// Something is wrong at a place of a document.
#[derive(Debug)]
pub struct LineError {
    /// The line.
    pub line: LineNumber,
    /// The character in the line.
    pub column: ColumnNumber,
    /// What is wrong there.
    pub reason: Reason,
}

/// What is wrong with a document.
#[derive(Debug)]
pub enum Reason {
    /// The text is no KDL 2.0.
    Syntax(String),
    /// There is too much of something.
    OverLimit {
        /// What there is too much of.
        what: &'static str,
        /// How much of it is allowed.
        max: u32,
    },
    /// A word that has no meaning there.
    UnknownWord {
        /// The word.
        word: String,
        /// The words that have one.
        known: Vec<&'static str>,
    },
    /// Something has to be there and is not.
    Missing(&'static str),
    /// A word stands there twice.
    Twice(String),
    /// The value of a word is of another kind.
    Wants {
        /// The word.
        word: &'static str,
        /// What it takes.
        wants: &'static str,
    },
    /// The unit of a number.
    Unit {
        /// As it was written.
        symbol: String,
        /// What is wrong with it.
        problem: UnitProblem,
    },
    /// Nothing can stand in this node.
    NoChildren,
    /// The system has no memory for the stack that this many blocks may take.
    NoStack(std::io::Error),
    /// A rule of the document's own.
    Document(Box<dyn Error + Send + Sync>),
}

impl LineError {
    pub(crate) fn no_stack(error: std::io::Error) -> Self {
        Self::at("", 0, Reason::NoStack(error))
    }

    /// The error at the byte `offset` of `text`.
    pub(crate) fn at(text: &str, offset: usize, reason: Reason) -> Self {
        let mut line = 0_u32;
        let mut column = 0_u32;
        for (_, c) in text.char_indices().take_while(|(at, _)| *at < offset) {
            if c == '\n' {
                line = line.saturating_add(1);
                column = 0;
            } else {
                column = column.saturating_add(1);
            }
        }
        Self {
            line: IndexFrom1::from_index(Index::<_, u32>::new(line))
                .expect("a text has fewer than 2³² lines"),
            column: IndexFrom1::from_index(Index::<_, u32>::new(column))
                .expect("a line has fewer than 2³² characters"),
            reason,
        }
    }
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (line, column) = (self.line.get(), self.column.get());
        write!(f, "line {line}, column {column}: {}", self.reason)
    }
}

impl Error for LineError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.reason {
            Reason::Document(e) => Some(e.as_ref()),
            Reason::NoStack(e) => Some(e),
            _ => None,
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(message) => write!(f, "not KDL 2.0: {message}"),
            Self::OverLimit { what, max } => {
                write!(f, "too many {what}, at most {max} are allowed")
            }
            Self::UnknownWord { word, known } if known.is_empty() => {
                write!(f, "`{word}` has no meaning here")
            }
            Self::UnknownWord { word, known } => {
                write!(
                    f,
                    "`{word}` has no meaning here, possible: {}",
                    known.join(", ")
                )
            }
            Self::Missing(what) => write!(f, "`{what}` is missing"),
            Self::Twice(word) => write!(f, "`{word}` stands here twice"),
            Self::Wants { word, wants } => write!(f, "`{word}` takes {wants}"),
            Self::Unit { symbol, problem } => write!(f, "the unit `{symbol}`: {problem}"),
            Self::NoChildren => f.write_str("nothing can stand in this node"),
            Self::NoStack(e) => write!(f, "no memory for so many blocks: {e}"),
            Self::Document(e) => write!(f, "{e}"),
        }
    }
}
