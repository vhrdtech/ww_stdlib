//! Any text to `ww_panel_kdl`.

use ww_panel_kdl::{Origin, compile, read, write};

/// Reads `input` as a panel. Returns whether it is one: then it is written and read back unchanged.
///
/// # Panics
/// When a panel comes back changed, or an error names no line of the text.
pub fn read_and_write(input: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(input) else {
        return false;
    };
    let panel = match read(text, Origin::Program) {
        Ok(panel) => panel,
        Err(e) => {
            assert!(
                (1..=text.lines().count().max(1) + 1).contains(&(e.line.get() as usize)),
                "{e}"
            );
            return false;
        }
    };
    let compiled = compile(text, Origin::Program).expect("it was read");
    assert_eq!(compiled.panel, panel);
    assert!(
        crate::walks::all_of_it(&compiled.bytes),
        "the check takes what the reader of text took"
    );
    let written = write(&panel).expect("a panel that was read can be written");
    let again = read(&written, Origin::Program).unwrap_or_else(|e| panic!("{e}\n{written}"));
    assert_eq!(again, panel, "{written}");
    true
}
