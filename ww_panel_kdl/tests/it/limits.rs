//! What the text itself is limited to. `ww_panel` tests the limits of panels.

use std::fmt::Write as _;
use ww_panel::KindOwned;
use ww_panel_kdl::{Origin, read};

fn error(text: &str) -> String {
    read(text, Origin::Program).unwrap_err().to_string()
}

#[test]
fn text_that_goes_too_deep_is_refused_before_it_is_parsed() {
    for unit in ["a {", "/*", "/* {"] {
        let e = error(&unit.repeat(20_000));
        assert!(
            e.ends_with("too many levels, at most 16 are allowed"),
            "{e}"
        );
    }
}

#[test]
fn text_that_is_too_long_is_refused() {
    let e = error(&" ".repeat(256 * 1024 + 1));
    assert_eq!(
        e,
        "line 1, column 1: too many bytes in the text, at most 262144 are allowed"
    );
}

#[test]
fn more_entries_than_a_panel_can_use() {
    let mut text = String::from(
        "panel p title=\"P\" words=1 {\n    uses {\n        device d api=\"a\"\n    }\n",
    );
    for i in 0..255 {
        writeln!(text, "    reading r{i} of=\"d.v{i}\" label=\"R\"").unwrap();
    }
    text.push_str("}\n");
    assert_eq!(
        error(&text),
        "line 259, column 5: 256 used entries, at most 255 are allowed"
    );
    let fits = text.replace("    reading r254 of=\"d.v254\" label=\"R\"\n", "");
    let panel = read(&fits, Origin::Program).unwrap();
    assert_eq!(panel.uses.len(), 255);
    let last = &panel.nodes[253].kind;
    assert!(
        matches!(last, KindOwned::Reading { of, .. } if of.get() == 254),
        "{last:?}"
    );
}

#[test]
fn more_nodes_than_a_panel_has() {
    let row = |i| format!("    row r{i}\n");
    let text = |n: usize| {
        let rows: String = (0..n).map(row).collect();
        format!("panel p title=\"P\" words=1 {{\n{rows}}}\n")
    };
    assert_eq!(read(&text(512), Origin::Program).unwrap().nodes.len(), 512);
    assert_eq!(
        error(&text(513)),
        "line 514, column 5: 513 nodes, at most 512 are allowed"
    );
}
