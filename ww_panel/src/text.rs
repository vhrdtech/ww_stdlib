//! What texts, ids and paths may hold.

use crate::limits::{Limit, OverLimit};

/// What is wrong with a text, an id or a path.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum TextFault {
    /// It is longer than its limit.
    TooLong(OverLimit),
    /// It holds a character that is not seen, or that turns the direction of the text.
    Hidden(char),
    /// It is empty.
    Empty,
    /// An id or a path holds a character that is not allowed there.
    NotAllowed(char),
    /// The id `self` stands for the level of a device.
    Reserved,
    /// A path has an empty name, or brackets without a number.
    BrokenPath,
}

impl core::fmt::Display for TextFault {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooLong(over) => over.fmt(f),
            Self::Hidden(c) => {
                write!(
                    f,
                    "the hidden character U+{:04X} is not allowed",
                    u32::from(*c)
                )
            }
            Self::Empty => f.write_str("the text is missing"),
            Self::NotAllowed(c) => write!(f, "`{c}` is not allowed here"),
            Self::Reserved => f.write_str("`self` is the level of the device"),
            Self::BrokenPath => {
                f.write_str("not a path: write names with dots between, as `output.voltage`")
            }
        }
    }
}

/// Whether `c` is a character that a reader doesn't see: a control character, one of no width, or one that turns the
/// direction of a text.
#[must_use]
pub const fn is_hidden(c: char) -> bool {
    matches!(c,
        '\0'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fffb}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

/// Checks a text against its limit and for hidden characters. Only a [text block](Limit::TextBlock) has lines.
pub fn check_text(text: &str, limit: Limit) -> Result<(), TextFault> {
    limit.check(text.len()).map_err(TextFault::TooLong)?;
    let lines = matches!(limit, Limit::TextBlock);
    match text
        .chars()
        .find(|c| is_hidden(*c) && !(lines && *c == '\n'))
    {
        Some(c) => Err(TextFault::Hidden(c)),
        None => Ok(()),
    }
}

/// Checks an id: a lowercase letter, then lowercase letters, digits, `-` and `_`.
pub fn check_id(id: &str) -> Result<(), TextFault> {
    Limit::Id.check(id.len()).map_err(TextFault::TooLong)?;
    let first = id.chars().next().ok_or(TextFault::Empty)?;
    if id == "self" {
        return Err(TextFault::Reserved);
    }
    if !first.is_ascii_lowercase() {
        return Err(TextFault::NotAllowed(first));
    }
    match id
        .chars()
        .find(|c| !matches!(c, 'a'..='z' | '0'..='9' | '-' | '_'))
    {
        Some(c) => Err(TextFault::NotAllowed(c)),
        None => Ok(()),
    }
}

/// Checks a path of names, `output.voltage` or `can[1].enabled`.
pub fn check_path(path: &str) -> Result<(), TextFault> {
    Limit::Path.check(path.len()).map_err(TextFault::TooLong)?;
    if path.is_empty() {
        return Err(TextFault::Empty);
    }
    if let Some(c) = path
        .chars()
        .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '[' | ']')))
    {
        return Err(TextFault::NotAllowed(c));
    }
    if path.split('.').all(is_segment) {
        Ok(())
    } else {
        Err(TextFault::BrokenPath)
    }
}

/// Whether `segment` is a name, or a name with a number in brackets.
fn is_segment(segment: &str) -> bool {
    let (name, index) = match segment.split_once('[') {
        Some((name, rest)) => (name, rest.strip_suffix(']')),
        None => (segment, Some("0")),
    };
    let named =
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && !name.contains(']');
    let numbered = index
        .is_some_and(|i| !i.is_empty() && i.len() <= 9 && i.bytes().all(|b| b.is_ascii_digit()));
    named && numbered
}
