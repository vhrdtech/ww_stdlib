//! The words that stand for one value of an enum each.

use ww_panel::{CallEffect, CanvasContent, ValueType};

pub(crate) const VALUE_TYPES: [(&str, ValueType); 3] = [
    ("number", ValueType::Number),
    ("bool", ValueType::Bool),
    ("text", ValueType::Text),
];

pub(crate) const EFFECTS: [(&str, CallEffect); 6] = [
    ("read", CallEffect::Read),
    ("edit", CallEffect::Edit),
    ("destructive", CallEffect::Destructive),
    ("actuate", CallEffect::Actuate),
    ("outbound", CallEffect::Outbound),
    ("reset", CallEffect::Reset),
];

pub(crate) const CONTENTS: [(&str, CanvasContent); 2] = [
    ("marks", CanvasContent::Marks),
    ("picture", CanvasContent::Picture),
];

/// The word for `value`, `None` for one of a newer version.
pub(crate) fn word_for<T: PartialEq>(
    words: &[(&'static str, T)],
    value: &T,
) -> Option<&'static str> {
    words
        .iter()
        .find(|(_, v)| v == value)
        .map(|(word, _)| *word)
}
