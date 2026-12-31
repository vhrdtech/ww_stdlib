//! A window layout: splits with a share each, and the tiles in them.

use exact_units::prefix::One;
use exact_units::units::{Ratio, Second};
use exact_units::{Bytes, Fixed, Millis};
use ww_kdl::{LineError, Node, Reason, Shown, Text, TextLimits, Units, Writer};

// --8<-- [start:layout]
/// A part of a window.
#[derive(Debug, PartialEq)]
enum Part {
    Split {
        side_by_side: bool,
        share: Percent,
        parts: Vec<Self>,
    },
    Tile {
        name: String,
        share: Percent,
        redraw: Option<Millis<u32>>,
    },
}

type Percent = Fixed<Ratio, exact_units::prefix::Centi, u8>;

const LIMITS: TextLimits = TextLimits {
    size: Bytes::new(64 * 1024),
    depth: 8,
};

fn read(text: &str) -> Result<Part, LineError> {
    let text = Text::parse(text, &LIMITS)?;
    let window = text.only("window")?;
    window.words()?.finish()?;
    let mut parts = window.children();
    let first = parts
        .next()
        .ok_or_else(|| window.error(Reason::Missing("split")))?;
    match parts.next() {
        Some(second) => Err(second.refuse("a window has one part, a split holds more")),
        None => part(first),
    }
}

fn part(node: Node<'_>) -> Result<Part, LineError> {
    node.is_called(&["split", "tile"])?;
    let mut words = node.words()?;
    let share = words.required("share")?;
    let percent = share.exact::<Ratio>(&Units::si())?.to();
    let share = percent.ok_or_else(|| share.wants("whole percents up to 255"))?;
    let part = if node.name() == "split" {
        let along = words.required("along")?;
        Part::Split {
            side_by_side: along.one_of(&[("row", true), ("column", false)])?,
            share,
            parts: node.children().map(part).collect::<Result<_, _>>()?,
        }
    } else {
        node.has_no_children()?;
        let redraw = words.property("redraw");
        let redraw = redraw.map(|e| e.exact::<Second>(&Units::si()).map(|t| t.to()));
        Part::Tile {
            name: words.required_argument("name")?.text()?.to_owned(),
            share,
            redraw: redraw.transpose()?.flatten(),
        }
    };
    words.finish()?;
    Ok(part)
}
// --8<-- [end:layout]

const TEXT: &str = "window {
    split along=row share=(%)100 {
        tile timeline share=(%)70 redraw=(ms)20
        split along=column share=0.3 {
            tile \"my panel\" share=(%)50
            tile log share=(%)50 redraw=(s)1.5
        }
    }
}
";

fn percent(n: u8) -> Percent {
    Percent::new(n)
}

#[test]
fn a_layout_with_units() {
    let tile = |name: &str, share, redraw: Option<u32>| Part::Tile {
        name: name.to_owned(),
        share: percent(share),
        redraw: redraw.map(Millis::new),
    };
    let right = Part::Split {
        side_by_side: false,
        share: percent(30),
        parts: vec![tile("my panel", 50, None), tile("log", 50, Some(1_500))],
    };
    let expected = Part::Split {
        side_by_side: true,
        share: percent(100),
        parts: vec![tile("timeline", 70, Some(20)), right],
    };
    assert_eq!(read(TEXT).unwrap(), expected);
}

#[test]
fn errors_name_their_place() {
    let cases = [
        (
            "along=row",
            "along=up",
            "line 2, column 11: `up` has no meaning here, possible: row, column",
        ),
        (
            "(ms)20",
            "(mV)20",
            "line 3, column 35: the unit `mV`: it measures something else",
        ),
        ("tile log", "tile", "line 6, column 13: `name` is missing"),
        (
            "tile log",
            "tile log log",
            "line 6, column 22: `log` has no meaning here",
        ),
        (
            "window {",
            "window {\n    tile a share=1",
            "line 3, column 5: a window has one part, a split holds more",
        ),
        (
            "window {",
            "window {\n    tile a share=1 {\n        b\n    }",
            "line 5, column 5: a window has one part",
        ),
        (
            "share=0.3",
            "share=0.333",
            "line 4, column 28: `share` takes whole percents up to 255",
        ),
        (
            "}\n}\n",
            "}\n}\nmore",
            "line 10, column 1: `more` has no meaning here",
        ),
    ];
    for (from, to, expected) in cases {
        assert!(TEXT.contains(from), "{from}");
        let e = read(&TEXT.replacen(from, to, 1)).expect_err(to).to_string();
        assert!(e.starts_with(expected), "{e}\nnot {expected}");
    }
}

#[test]
fn a_document_is_written_as_it_is_read() {
    let mut w = Writer::new();
    w.node("window").open();
    w.node("tile")
        .argument(Shown::Word("my panel"))
        .property(
            "share",
            Shown::Number(
                ww_kdl::Decimal {
                    digits: 1,
                    decimals: 0,
                },
                None,
            ),
        )
        .end();
    w.close();
    let text = w.finish();
    assert_eq!(text, "window {\n    tile \"my panel\" share=1\n}\n");
    assert!(matches!(read(&text), Ok(Part::Tile { .. })));
}

#[test]
fn texts_come_back_with_every_character() {
    let hard = "a \"b\" \\ c\n\t\r\u{7}\u{200e}\u{2028}\u{2067}\u{feff} – 20 °C, µV, 日本 #{";
    let mut w = Writer::new();
    w.node("t").argument(Shown::Text(hard)).end();
    let text = w.finish();
    let read = Text::parse(&text, &LIMITS).unwrap();
    let node = read.only("t").unwrap();
    let back = node
        .words()
        .unwrap()
        .required_argument("t")
        .unwrap()
        .text()
        .unwrap()
        .to_owned();
    assert_eq!(back, hard);
}

#[test]
fn no_text_uses_up_the_stack() {
    let units = [
        "a {",
        "/*",
        "/* {",
        "a*/*/*",
        "a { // }\n",
        "a { // }\r",
        "a { \"}\"\n",
        "a \"\\q {\"\n",
        "a b=} {",
        "a { b=}\n",
        "a { (}",
        "a #\"\"# {",
        "a \"\"\"\n{",
        "a {\u{2028}//}\u{2028}",
        "}{",
        "a \"{",
        "\"/*\" */",
    ];
    for unit in units {
        for times in [40, 4_000, 16_000] {
            let text = unit.repeat(times);
            let limits = TextLimits {
                size: Bytes::new(256 * 1024),
                depth: 8,
            };
            // on a stack far below the one a thread gets
            std::thread::scope(|scope| {
                let small = std::thread::Builder::new().stack_size(768 * 1024);
                let read = small.spawn_scoped(scope, || Text::parse(&text, &limits).map(drop));
                let read = read.unwrap().join().unwrap();
                assert!(
                    read.is_err() || !unit.contains('{'),
                    "{unit:?} {times} times"
                );
            });
        }
    }
}

#[test]
fn braces_in_strings_and_comments_are_no_levels() {
    let text =
        "t a=\"{{{{{{{{{{{{\" /* {{{{{{{{{{{{ /* */ */ b=#\"{{{\"{{{{{{{{{\"# // {{{{{{{{{{{{\n";
    let read = Text::parse(text, &LIMITS).unwrap();
    assert_eq!(read.nodes().count(), 1);
    let many = "t \"{\"\n".repeat(4_097);
    let e = Text::parse(&many, &LIMITS)
        .map(drop)
        .unwrap_err()
        .to_string();
    assert_eq!(
        e,
        "line 4097, column 3: too many blocks, at most 4096 are allowed"
    );
}

#[test]
fn whole_units_are_the_same_as_scaled_ones() {
    let seconds: Fixed<Second, One, u32> = Fixed::new(2);
    let text = Text::parse("t a=(ms)2000", &LIMITS).unwrap();
    let node = text.only("t").unwrap();
    let a = node.words().unwrap().required("a").unwrap();
    assert_eq!(a.exact::<Second>(&Units::si()).unwrap().to(), Some(seconds));
}
