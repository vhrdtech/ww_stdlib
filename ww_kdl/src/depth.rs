//! How deep a text goes, before the parser follows it.
//!
//! The parser calls itself for each block in a block, so deep text would use up the stack. In a text without errors
//! [`blocks`] finds its depth. After an error the parser goes on where it sees fit, and may take the end of a block for
//! a part of a wrong value: then only the number of blocks bounds the depth, and [`with_room`] has the stack for it.

use crate::error::{LineError, Reason};
use crate::read::{BLOCKS_MAX, TextLimits};

/// Stack that the parser takes for one block, with a margin: 10 KiB were measured without optimization.
#[cfg(not(target_family = "wasm"))]
const BLOCK_STACK: usize = 24 * 1024;

/// Blocks that fit the stack every thread has.
#[cfg(not(target_family = "wasm"))]
const BLOCKS_IN_PLACE: u16 = 32;

/// How many blocks and comments a text opens. Fails when it goes deeper than the limit, or opens too many.
pub(crate) fn blocks(text: &str, limits: &TextLimits) -> Result<u16, LineError> {
    let bytes = text.as_bytes();
    let (mut depth, mut count, mut at) = (0_u32, 0_u16, 0_usize);
    while let Some(rest) = bytes.get(at..).filter(|rest| !rest.is_empty()) {
        let (len, opened) = match rest {
            [b'{', ..] => {
                depth = depth.saturating_add(1);
                (1, 1)
            }
            [b'}', ..] => {
                depth = depth.saturating_sub(1);
                (1, 0)
            }
            [b'/', b'/', ..] => (line(rest), 0),
            [b'/', b'*', ..] => {
                comment(rest, limits.depth).ok_or_else(|| too_deep(text, at, limits))?
            }
            [b'"', ..] => (string(rest, 0), 0),
            [b'#', ..] => {
                let hashes = rest.iter().take_while(|b| **b == b'#').count();
                match rest.get(hashes..) {
                    Some(quoted @ [b'"', ..]) => (hashes.saturating_add(string(quoted, hashes)), 0),
                    _ => (hashes, 0),
                }
            }
            _ => (1, 0),
        };
        if depth > limits.depth.into() {
            return Err(too_deep(text, at, limits));
        }
        // a broken text may hide the start of a block from this scan, so those in strings and comments count too
        let hidden = rest.get(1..len).unwrap_or_default();
        let braces = hidden.split(|b| *b == b'{').count().saturating_sub(1);
        let comments = match rest {
            // counted already
            [b'/', b'*', ..] => 0,
            _ => hidden.windows(2).filter(|w| *w == b"/*").count(),
        };
        let hidden = braces.saturating_add(comments);
        count = u16::try_from(hidden)
            .ok()
            .and_then(|hidden| count.checked_add(hidden)?.checked_add(opened))
            .filter(|count| *count <= BLOCKS_MAX.get())
            .ok_or_else(|| {
                let (what, max) = ("blocks", BLOCKS_MAX.get().into());
                LineError::at(text, at, Reason::OverLimit { what, max })
            })?;
        at = at.saturating_add(len);
    }
    Ok(count)
}

fn too_deep(text: &str, at: usize, limits: &TextLimits) -> LineError {
    let (what, max) = ("levels", limits.depth.into());
    LineError::at(text, at, Reason::OverLimit { what, max })
}

/// Bytes before the end of the line. KDL knows more ends than `\n`.
fn line(bytes: &[u8]) -> usize {
    let ends = |at: usize| {
        matches!(
            bytes.get(at..),
            Some(
                [b'\n' | b'\r' | 0x0b | 0x0c, ..]
                    // U+0085, U+2028 and U+2029
                    | [0xc2, 0x85, ..]
                    | [0xe2, 0x80, 0xa8 | 0xa9, ..]
            )
        )
    };
    (0..bytes.len()).find(|at| ends(*at)).unwrap_or(bytes.len())
}

/// The length of the comment that `bytes` start with, and how many comments it holds. `None`: it goes too deep.
fn comment(bytes: &[u8], depth_max: u8) -> Option<(usize, u16)> {
    let (mut depth, mut count, mut at) = (0_u8, 0_u16, 0_usize);
    while let Some(rest) = bytes.get(at..).filter(|rest| !rest.is_empty()) {
        let len = match rest {
            [b'/', b'*', ..] => {
                depth = depth.checked_add(1).filter(|depth| *depth <= depth_max)?;
                count = count.saturating_add(1);
                2
            }
            [b'*', b'/', ..] => {
                depth = depth.saturating_sub(1);
                2
            }
            _ => 1,
        };
        at = at.saturating_add(len);
        if depth == 0 {
            break;
        }
    }
    Some((at, count))
}

/// The length of the string that `bytes` start with. A raw string has `hashes` after its quotes, and no escapes.
fn string(bytes: &[u8], hashes: usize) -> usize {
    let quotes = if bytes.starts_with(b"\"\"\"") { 3 } else { 1 };
    let mut end = vec![b'"'; quotes];
    end.resize(quotes.saturating_add(hashes), b'#');
    let mut at = quotes;
    while let Some(rest) = bytes.get(at..).filter(|rest| !rest.is_empty()) {
        if rest.starts_with(&end) {
            return at.saturating_add(end.len());
        }
        let escape = hashes == 0 && rest.starts_with(b"\\");
        at = at.saturating_add(if escape { 2 } else { 1 });
    }
    bytes.len()
}

/// Runs `parse` where the stack is large enough for `blocks` in each other.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn with_room<T: Send>(
    blocks: u16,
    parse: impl FnOnce() -> Result<T, LineError> + Send,
) -> Result<T, LineError> {
    if blocks <= BLOCKS_IN_PLACE {
        return parse();
    }
    let stack = BLOCK_STACK.saturating_mul(blocks.into());
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .name("kdl".to_owned())
            .stack_size(stack.max(2 * 1024 * 1024))
            .spawn_scoped(scope, parse)
            .map_err(LineError::no_stack)?;
        thread
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

/// Runs `parse` in place: there are no threads, and the runtime ends a program whose stack is used up.
#[cfg(target_family = "wasm")]
pub(crate) fn with_room<T>(
    _blocks: u16,
    parse: impl FnOnce() -> Result<T, LineError>,
) -> Result<T, LineError> {
    parse()
}
