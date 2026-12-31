//! Changes and events of an open panel.

use crate::build::{bytes, entry, node, panel, reading};
use exact_units::units;
use ww_api::shrink_wrap::{DeserializeShrinkWrap, SerializeShrinkWrapOwned};
use ww_panel::{
    ActOwned, Batch, BatchOwned, CallEffect, ChangeOwned, Count, Event, EventNumber, EventOwned,
    Index, KindOwned, NodeOwned, Number, PanelOwned, Revision, UseIndex, UseKindOwned, ValueOwned,
    check_batch, check_event,
};

/// A section with two readings, a field and a button after it.
fn open() -> PanelOwned {
    let mut panel = panel();
    let effect = CallEffect::Edit;
    panel.uses.push(entry("go", UseKindOwned::Call { effect }));
    let field = KindOwned::Field {
        to: UseIndex::new(0),
        min: None,
        max: None,
        step: None,
    };
    panel.nodes = vec![
        node("s", None, KindOwned::Section),
        reading("a", Some(0)),
        reading("b", Some(0)),
        node("set", None, field),
        node(
            "go",
            None,
            KindOwned::Button {
                does: UseIndex::new(1),
            },
        ),
    ];
    panel
}

fn change(change: ChangeOwned) -> Result<(), String> {
    let batch = BatchOwned {
        revision: Revision::new(0),
        seen: None,
        full: false,
        changes: vec![change],
    };
    let (panel, batch) = (bytes(&open()), batch.to_ww_bytes_owned().unwrap());
    let batch = Batch::from_ww_bytes(&batch).unwrap();
    check_batch(&panel, &batch, &units::TABLE).map_err(|e| e.to_string())
}

fn section(nodes: Vec<NodeOwned>) -> Result<(), String> {
    change(ChangeOwned::Section {
        node: "s".to_owned(),
        nodes,
    })
}

fn event(node: &str, what: ActOwned) -> Result<(), String> {
    let event = EventOwned {
        number: EventNumber::new(1),
        node: node.to_owned(),
        what,
    };
    let (panel, event) = (bytes(&open()), event.to_ww_bytes_owned().unwrap());
    let event = Event::from_ww_bytes(&event).unwrap();
    check_event(&panel, &event, &units::TABLE).map_err(|e| e.to_string())
}

#[test]
fn a_section_gets_other_nodes() {
    // `a` was in the section and may come back, `set` stands elsewhere
    section(vec![reading("a", None), reading("c", None)]).unwrap();
    let e = section(vec![reading("c", None), reading("set", None)]).unwrap_err();
    assert_eq!(e, "node 1 `set`: another part has this id already");
    let e = section(vec![reading("s", None)]).unwrap_err();
    assert_eq!(e, "node 0 `s`: another part has this id already");
    let deep = |i: u16| node(&format!("d{i}"), i.checked_sub(1), KindOwned::Section);
    section((0..5).map(deep).collect()).unwrap();
    let e = section((0..6).map(deep).collect()).unwrap_err();
    assert_eq!(e, "node 5 `d5`: 7 levels of nodes, at most 6 are allowed");
    let other = ChangeOwned::Section {
        node: "a".to_owned(),
        nodes: Vec::new(),
    };
    assert!(change(other).unwrap_err().starts_with("change 0 `a`: "));
}

#[test]
fn values_and_rows_fit_what_the_panel_lists() {
    let value = |of, value| {
        change(ChangeOwned::Value {
            of: UseIndex::new(of),
            value,
        })
    };
    value(0, ValueOwned::Missing).unwrap();
    assert!(value(0, ValueOwned::Text("x".to_owned())).is_err());
    assert!(value(1, ValueOwned::Missing).is_err());
    assert!(value(9, ValueOwned::Missing).is_err());
    let rows = ChangeOwned::Rows {
        of: UseIndex::new(0),
        rows: Count::new(1),
        first: Index::new(0),
        cells: Vec::new(),
    };
    assert!(change(rows).is_err());
}

#[test]
fn a_control_goes_off_with_a_reason() {
    let off = |node: &str, why: &str| {
        change(ChangeOwned::Off {
            node: node.to_owned(),
            why: why.to_owned(),
        })
    };
    off("set", "The output is on").unwrap();
    assert!(off("set", "").is_err());
    assert!(off("none", "Because").is_err());
    change(ChangeOwned::On {
        node: "set".to_owned(),
    })
    .unwrap();
}

#[test]
fn an_event_names_a_control_that_can_do_it() {
    let number = ValueOwned::Number(Number {
        digits: 5,
        decimals: Count::new(0),
        unit: Some(ww_panel::UnitIndex::new(0)),
    });
    event("set", ActOwned::Set(number.clone())).unwrap();
    event("go", ActOwned::Press).unwrap();
    for (node, what) in [
        ("set", ActOwned::Press),
        ("go", ActOwned::Set(number.clone())),
        ("a", ActOwned::Set(number.clone())),
        ("s", ActOwned::Press),
        ("none", ActOwned::Press),
        ("set", ActOwned::Set(ValueOwned::Bool(true))),
    ] {
        assert!(event(node, what.clone()).is_err(), "{node} {what:?}");
    }
}
