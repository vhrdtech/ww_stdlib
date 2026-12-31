//! Every error names its line and column.

use crate::round_trip::{BOARD, SUPPLY};
use ww_panel_kdl::{Origin, read};

/// The error of `text` after `from` in it is replaced with `to`.
fn error(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from}");
    read(&text.replacen(from, to, 1), Origin::Program)
        .expect_err(to)
        .to_string()
}

#[test]
fn text_that_is_no_kdl() {
    let e = error(SUPPLY, "is=#false", "is=false");
    assert!(e.starts_with("line 26, column 46: not KDL 2.0: "), "{e}");
    let e = read("panel p title=\"P\" {\n", Origin::Program)
        .unwrap_err()
        .to_string();
    assert!(e.starts_with("line "), "{e}");
}

#[test]
fn letters_of_more_than_one_byte_count_as_one_column() {
    let e = error(SUPPLY, "title=\"Now\"", "title=\"Jetzt äöü\" colour=red");
    assert_eq!(
        e.split(',').next().map(|_| &e[..30]),
        Some("line 17, column 35: `colour` h"),
        "{e}"
    );
}

#[test]
fn words_of_the_text() {
    let cases = [
        (
            "switch on",
            "toggle on",
            "line 15, column 9: `toggle` has no meaning here, possible: section, tabs",
        ),
        (
            "effect=edit",
            "effect=change",
            "line 10, column 20: `change` has no meaning here, possible: read, edit",
        ),
        (
            "digits=4",
            "digits=four",
            "line 18, column 68: `digits` takes a whole number that is not too large",
        ),
        (
            "digits=4",
            "digits=4 digits=5",
            "line 18, column 77: `digits` stands here twice",
        ),
        (
            "max=(V)24",
            "max=24e3",
            "line 13, column 61: `max` takes a decimal number of at most 9 digits",
        ),
        (
            "max=(V)24",
            "max=(Vault)24",
            "line 13, column 61: the unit `Vault`: no unit is called so",
        ),
        ("of=energy ", "", "line 20, column 9: `of` is missing"),
        (
            "of=energy",
            "of=power",
            "line 20, column 19: `uses` has no entry `power` before this",
        ),
        (
            "table result of",
            "table result extra of",
            "line 24, column 22: `extra` has no meaning here",
        ),
        (
            "words=1",
            "words=2",
            "line 1, column 35: this version knows the words up to 1",
        ),
        (
            "is=#false ",
            "",
            "line 26, column 13: it needs one of `is`, `is-not`, `above` and `below`",
        ),
        (
            "is=#false",
            "is=#false above=3",
            "line 26, column 13: it needs one of",
        ),
        (
            "label=\"Energy\"",
            "label=\"Energy\" {\n            reading x\n        }",
            "line 21, column 13: nothing can stand in this node",
        ),
    ];
    for (from, to, expected) in cases {
        let e = error(SUPPLY, from, to);
        assert!(e.starts_with(expected), "{e}\nnot {expected}");
    }
}

#[test]
fn what_the_check_finds() {
    let cases = [
        (
            "table result",
            "table run",
            "line 25, column 9: another part has this id already",
        ),
        (
            "section now",
            "section Now",
            "line 17, column 5: id: `N` is not allowed here",
        ),
        (
            "section now title=\"Now\"",
            "section now",
            "line 17, column 5: label: the text is missing",
        ),
        (
            "step=(mV)10",
            "step=(mA)10",
            "line 13, column 9: the units measure different things",
        ),
        (
            "step=(mV)10",
            "step=(mV)0",
            "line 13, column 9: a step or a span has to be above 0",
        ),
        (
            "max=(V)24",
            "min=(kV)1 max=(V)24",
            "line 13, column 9: the maximum is below the minimum",
        ),
        (
            "digits=4",
            "digits=0",
            "line 18, column 9: 1 to 9 digits are possible",
        ),
        (
            "of=vout",
            "of=steps",
            "line 21, column 9: it can't use an entry of this kind",
        ),
        (
            "does=sweep",
            "does=energy",
            "line 25, column 9: it can't use an entry of this kind",
        ),
        (
            " help=\"Energy given out since the last reset\"",
            "",
            "line 20, column 9: a help text is missing",
        ),
        (
            "label=\"Energy\"",
            "label=\"Ener\u{200b}gy\"",
            "line 20, column 9: label: the hidden character U+200B is not allowed",
        ),
        (
            "psu.output.enabled",
            "self.output.enabled",
            "line 15, column 19: only a panel of a device can use `self`",
        ),
        (
            "output.voltage\"",
            "output..voltage\"",
            "line 13, column 21: path: not a path",
        ),
        (
            "device psu",
            "device self",
            "line 4, column 20: `uses` has no entry `psu` before this",
        ),
        (
            "column voltage",
            "column load",
            "line 6, column 9: another part has this id already",
        ),
    ];
    for (from, to, expected) in cases {
        let e = error(SUPPLY, from, to);
        assert!(e.starts_with(expected), "{e}\nnot {expected}");
    }
}

#[test]
fn places_in_a_grid_and_a_free_area() {
    let cases = [
        (
            " column=1 row=1 column-span=6",
            "",
            "line 18, column 9: a part of a grid needs its cell",
        ),
        (
            " x=20 y=30 width=120 height=40",
            "",
            "line 24, column 9: a part of a grid needs its cell, and a part of a free area its place and size",
        ),
        (
            "column=7",
            "column=6",
            "line 19, column 9: another part has this cell of the grid already",
        ),
        (
            "column=7",
            "column=8",
            "line 19, column 9: it reaches out of its container",
        ),
        (
            "column=7",
            "column=0",
            "line 19, column 44: `column` takes a number from 1 on",
        ),
        ("row=2 ", "", "line 20, column 9: `row` is missing"),
        (
            "row-span=2",
            "row-span=0",
            "line 20, column 9: it has no size",
        ),
        (
            "x=20 y=30 width=120 height=40",
            "column=1 row=1",
            "line 24, column 9: its container has no such places",
        ),
        (
            "x=20",
            "x=600",
            "line 24, column 9: it reaches out of its container",
        ),
        (
            "x=20",
            "x=20 row=1",
            "line 24, column 9: a part has a cell of a grid or a place in points, not both",
        ),
        (
            "chart flow of=amps",
            "chart flow of=amps x=1 y=1 width=1 height=1",
            "line 43, column 13: its container has no such places",
        ),
        (
            "columns=12",
            "columns=0",
            "line 17, column 5: it has no size",
        ),
    ];
    for (from, to, expected) in cases {
        let e = error(BOARD, from, to);
        assert!(e.starts_with(expected), "{e}\nnot {expected}");
    }
}

#[test]
fn a_panel_of_a_device_uses_its_own_items_only() {
    let text = "panel p title=\"P\" words=1 {
    reading v of=\"self.output.voltage\" label=\"Voltage\"
}
";
    let panel = read(text, Origin::Device).unwrap();
    assert_eq!(ww_panel_kdl::write(&panel).unwrap(), text);
    let e = read(SUPPLY, Origin::Device).unwrap_err().to_string();
    assert_eq!(
        e,
        "line 3, column 9: a panel of a device uses only items of its own level, `self`"
    );
}
