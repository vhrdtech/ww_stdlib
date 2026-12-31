//! Fuzz target bodies that also replay as tests (`replay`), on stable Rust.

pub mod text;

/// The check and both walks of the reader over any bytes, shared with the tests of `ww_panel`.
#[path = "../../ww_panel/tests/it/walks.rs"]
pub mod walks;

#[cfg(test)]
mod replay;
