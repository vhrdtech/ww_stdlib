//! KDL 2.0 documents read strictly (STD-155): for a crate that has a document format of its own.
//!
//! [`Text::parse`] reads the text within [`TextLimits`], so text from anywhere is safe to read. A [`Node`] gives its
//! [`Words`]: each argument and property is asked for by name, and [`Words::finish`] refuses what nobody asked for. A
//! number may carry a unit, `(mV)10`, which [`Units`] reads. Every error is a [`LineError`] with its line and column.
//! [`Writer`] writes the same documents.
//!
//! The words of a document and what they mean stay with the crate that has them.

mod depth;
mod error;
mod number;
mod read;
mod write;

pub use error::{ColumnNumber, LineError, LineNumber, Reason};
pub use number::{Decimal, Quantity, Unit, UnitProblem, Units};
pub use read::{BLOCKS_MAX, Block, Entry, Node, Spot, Text, TextLimits, Words};
pub use write::{Shown, Writer};
