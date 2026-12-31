//! Each limit: the largest number passes, one more is refused by the limit's name.

use crate::build::{bytes, cell, entry, node, panel, reading, verdict, volt, with};
use exact_units::units;
use ww_api::shrink_wrap::{DeserializeShrinkWrap, SerializeShrinkWrapOwned};
use ww_panel::check::Fault;
use ww_panel::limits::Limit;
use ww_panel::{
    Batch, BatchOwned, CanvasContent, ChangeOwned, ChoiceOptionOwned, ColumnOwned, ComparisonOwned,
    ConditionOwned, Count, Index, KindOwned, Millis, NodeOwned, Number, Origin, PanelOwned, Points,
    RateGate, Revision, UnitIndex, UseIndex, UseKindOwned, ValueOwned, check, check_batch,
};

/// The limit that refuses a panel, `None` when it passes.
fn refused_by(panel: &PanelOwned, origin: Origin) -> Option<(Limit, usize)> {
    let bytes = bytes(panel);
    over(check(&bytes, origin, &units::TABLE).err().map(|e| e.fault))
}

fn over(fault: Option<Fault>) -> Option<(Limit, usize)> {
    fault.map(|fault| match fault {
        Fault::OverLimit(over) | Fault::Text(_, ww_panel::TextFault::TooLong(over)) => {
            (over.limit, over.found)
        }
        other => panic!("{other}"),
    })
}

/// `make` with as much as the limit allows passes, and with one more it is refused.
fn holds(limit: Limit, make: impl Fn(usize) -> PanelOwned) {
    let max = usize::try_from(limit.max()).unwrap();
    assert_eq!(refused_by(&make(max), Origin::Program), None, "{limit:?}");
    let more = max + 1;
    assert_eq!(
        refused_by(&make(more), Origin::Program),
        Some((limit, more))
    );
}

fn long(len: usize) -> String {
    "a".repeat(len)
}

fn one(change: impl FnOnce(&mut NodeOwned)) -> PanelOwned {
    let mut node = reading("n", None);
    change(&mut node);
    with(vec![node])
}

#[test]
fn nodes() {
    holds(Limit::Nodes, |n| {
        with((0..n).map(|i| reading(&format!("n{i}"), None)).collect())
    });
}

#[test]
fn depth() {
    holds(Limit::Depth, |n| {
        let parent = |i: usize| i.checked_sub(1).map(|i| u16::try_from(i).unwrap());
        let last = reading("last", parent(n - 1));
        let sections = (0..n - 1).map(|i| node(&format!("s{i}"), parent(i), KindOwned::Section));
        with(sections.chain([last]).collect())
    });
}

#[test]
fn uses() {
    holds(Limit::Uses, |n| PanelOwned {
        uses: (0..n)
            .map(|i| entry(&format!("u{i}"), UseKindOwned::Setting))
            .collect(),
        ..panel()
    });
}

#[test]
fn unit_list() {
    holds(Limit::Units, |n| PanelOwned {
        units: (0..n).map(|_| volt("V")).collect(),
        ..panel()
    });
}

#[test]
fn conditions() {
    let condition = ConditionOwned {
        of: UseIndex::new(0),
        test: ComparisonOwned::Is(ValueOwned::Missing),
        why: "It is so".to_owned(),
    };
    holds(Limit::Conditions, |n| {
        one(|node| node.conditions = vec![condition.clone(); n])
    });
}

#[test]
fn options() {
    let option = |i: usize| ChoiceOptionOwned {
        value: ValueOwned::Number(Number {
            digits: i32::try_from(i).unwrap(),
            decimals: Count::new(0),
            unit: Some(UnitIndex::new(0)),
        }),
        label: String::new(),
    };
    holds(Limit::Options, |n| {
        let (to, options) = (UseIndex::new(0), (0..n).map(option).collect());
        one(|node| node.kind = KindOwned::Choice { to, options })
    });
}

#[test]
fn ids() {
    holds(Limit::Id, |n| one(|node| node.id = long(n)));
    holds(Limit::Id, |n| PanelOwned {
        id: long(n),
        ..panel()
    });
}

#[test]
fn paths() {
    let device = |api: String| entry("d", UseKindOwned::Device { api });
    let with_uses = |uses| PanelOwned { uses, ..panel() };
    holds(Limit::Path, |n| with_uses(vec![device(long(n))]));
    holds(Limit::Path, |n| {
        let (device_at, path) = (Some(UseIndex::new(0)), long(n));
        let item = UseKindOwned::Item {
            device: device_at,
            path,
        };
        with_uses(vec![device("api".to_owned()), entry("", item)])
    });
}

#[test]
fn symbols() {
    holds(Limit::Symbol, |n| PanelOwned {
        units: vec![volt(&long(n))],
        ..panel()
    });
}

#[test]
fn labels() {
    holds(Limit::Label, |n| one(|node| node.label = long(n)));
    holds(Limit::Label, |n| PanelOwned {
        title: long(n),
        ..panel()
    });
}

#[test]
fn helps() {
    holds(Limit::Help, |n| one(|node| node.help = long(n)));
    holds(Limit::Help, |n| PanelOwned {
        help: long(n),
        ..panel()
    });
    holds(Limit::Help, |n| {
        let (of, test) = (UseIndex::new(0), ComparisonOwned::Is(ValueOwned::Missing));
        one(|node| {
            node.conditions = vec![ConditionOwned {
                of,
                test,
                why: long(n),
            }];
        })
    });
}

#[test]
fn text_blocks() {
    holds(Limit::TextBlock, |n| {
        one(|node| node.kind = KindOwned::Text { text: long(n) })
    });
}

#[test]
fn table_columns() {
    let column = |i: usize| ColumnOwned {
        id: format!("c{i}"),
        label: String::new(),
        unit: None,
    };
    holds(Limit::TableColumns, |n| PanelOwned {
        uses: vec![entry(
            "t",
            UseKindOwned::Table {
                columns: (0..n).map(column).collect(),
            },
        )],
        ..panel()
    });
}

#[test]
fn grids() {
    let small = |n: usize| u8::try_from(n).unwrap();
    let wide = |n: usize| u16::try_from(n).unwrap();
    let grid = |columns: usize, position| {
        let columns = Count::new(small(columns));
        let mut part = reading("n", Some(0));
        part.position = position;
        with(vec![node("g", None, KindOwned::Grid { columns }), part])
    };
    holds(Limit::GridColumns, |n| grid(n, cell(0, 0, 1, 1)));
    holds(Limit::GridRows, |n| grid(1, cell(0, wide(n - 1), 1, 1)));
    holds(Limit::GridSpan, |n| grid(24, cell(0, 0, small(n), 1)));
    holds(Limit::GridSpan, |n| grid(24, cell(0, 0, 1, wide(n))));
}

#[test]
fn free_areas() {
    let area = |width: usize, height: usize| {
        let points = |n: usize| Points::new(u16::try_from(n).unwrap());
        let (width, height) = (points(width), points(height));
        with(vec![node("f", None, KindOwned::Free { width, height })])
    };
    holds(Limit::FreeSide, |n| area(n, 1));
    holds(Limit::FreeSide, |n| area(1, n));
}

#[test]
fn descriptions() {
    for (origin, limit) in [
        (Origin::Program, Limit::ProgramDescription),
        (Origin::Device, Limit::DeviceDescription),
    ] {
        let max = usize::try_from(limit.max()).unwrap();
        // the size is judged before the content: zeros are no panel, and say so only up to the limit
        let zeros = vec![0; max + 1];
        let fault = |bytes| check(bytes, origin, &units::TABLE).err().map(|e| e.fault);
        assert_eq!(over(fault(&zeros)), Some((limit, max + 1)));
        let within = fault(&zeros[..max]);
        assert!(!matches!(within, Some(Fault::OverLimit(_))), "{within:?}");
    }
}

/// The limit that refuses one change of a panel with a table of one column and a canvas.
fn batch_refused_by(changes: Vec<ChangeOwned>) -> Option<(Limit, usize)> {
    let column = ColumnOwned {
        id: "c".to_owned(),
        label: String::new(),
        unit: None,
    };
    let mut panel = panel();
    panel.uses.push(entry(
        "t",
        UseKindOwned::Table {
            columns: vec![column],
        },
    ));
    let draws = CanvasContent::Picture;
    let mut canvas = node("canvas", None, KindOwned::Canvas { draws });
    canvas.help = "A picture".to_owned();
    panel.nodes = vec![canvas];
    verdict(&panel).unwrap();
    let batch = BatchOwned {
        revision: Revision::new(0),
        seen: None,
        full: false,
        changes,
    };
    let (panel, batch) = (bytes(&panel), batch.to_ww_bytes_owned().unwrap());
    let batch = Batch::from_ww_bytes(&batch).unwrap();
    over(
        check_batch(&panel, &batch, &units::TABLE)
            .err()
            .map(|e| e.fault),
    )
}

#[test]
fn batch_values() {
    let value = ChangeOwned::Value {
        of: UseIndex::new(0),
        value: ValueOwned::Missing,
    };
    assert_eq!(batch_refused_by(vec![value.clone(); 256]), None);
    assert_eq!(
        batch_refused_by(vec![value; 257]),
        Some((Limit::BatchValues, 257))
    );
}

#[test]
fn table_rows() {
    let rows = |rows| {
        vec![ChangeOwned::Rows {
            of: UseIndex::new(1),
            rows: Count::new(rows),
            first: Index::new(rows - 1),
            cells: vec![ValueOwned::Missing],
        }]
    };
    assert_eq!(batch_refused_by(rows(1_000)), None);
    assert_eq!(
        batch_refused_by(rows(1_001)),
        Some((Limit::TableRows, 1_001))
    );
}

#[test]
fn picture_sides() {
    let strip = |width: u16, height: u16| {
        vec![ChangeOwned::Strip {
            node: "canvas".to_owned(),
            width: Count::new(width),
            height: Count::new(height),
            first: Index::new(height - 1),
            rgba: vec![0; usize::from(width) * 4],
        }]
    };
    assert_eq!(batch_refused_by(strip(2_048, 2_048)), None);
    assert_eq!(
        batch_refused_by(strip(2_049, 1)),
        Some((Limit::PictureSide, 2_049))
    );
    assert_eq!(
        batch_refused_by(strip(1, 2_049)),
        Some((Limit::PictureSide, 2_049))
    );
}

#[test]
fn rates() {
    for limit in [
        Limit::BatchesPerSecond,
        Limit::PicturesPerSecond,
        Limit::PictureBytesPerSecond,
    ] {
        let mut gate = RateGate::new(limit);
        let at = |ms| Millis::new(ms);
        assert!(gate.admit(at(5_000), limit.max()), "{limit:?}");
        assert!(!gate.admit(at(5_999), 1), "{limit:?}");
        assert!(gate.admit(at(6_000), 1), "{limit:?}");
        assert!(!gate.admit(at(6_001), limit.max()), "{limit:?}");
        assert!(gate.admit(at(6_002), limit.max() - 1), "{limit:?}");
        assert!(!gate.admit(at(6_003), u32::MAX), "{limit:?}");
    }
}

/// Counts that a host holds to a limit itself: nothing in a description has them.
#[test]
fn counts_of_a_host() {
    for (limit, max) in [
        (Limit::Panels, 16),
        (Limit::MenuEntries, 32),
        (Limit::OpenCopies, 8),
    ] {
        assert_eq!(limit.max(), max);
        assert_eq!(limit.check(usize::try_from(max).unwrap()), Ok(()));
        let e = limit.check(usize::try_from(max).unwrap() + 1).unwrap_err();
        assert!(
            e.to_string()
                .ends_with(&format!("at most {max} are allowed")),
            "{e}"
        );
    }
}

#[test]
fn every_limit_has_its_own_words() {
    let mut words: Vec<_> = Limit::ALL
        .iter()
        .map(|limit| limit.check(usize::MAX).unwrap_err().to_string())
        .collect();
    words.sort();
    words.dedup();
    assert_eq!(words.len(), Limit::ALL.len());
}
