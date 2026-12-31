//! Bytes from anywhere: the check says no, and nothing panics.

use crate::build::{bytes, cell, entry, node, reading, volt, with};
use crate::walks::all_of_it;
use exact_units::units;
use ww_panel::{
    Count, KindOwned, NodeIndex, NodeOwned, Number, Origin, UnitIndex, UseIndex, UseKindOwned,
    check, is_hidden,
};

fn sample() -> Vec<u8> {
    let mut panel = with(vec![
        node(
            "g",
            None,
            KindOwned::Grid {
                columns: Count::new(3),
            },
        ),
        NodeOwned {
            position: cell(0, 0, 2, 1),
            ..reading("a", Some(0))
        },
        reading("b", None),
    ]);
    panel.uses.push(entry("s", UseKindOwned::Setting));
    panel.units.push(volt("V"));
    bytes(&panel)
}

#[test]
fn bytes_that_were_cut() {
    let whole = sample();
    all_of_it(&whole);
    for len in 0..whole.len() {
        all_of_it(&whole[..len]);
        all_of_it(&whole[len..]);
    }
}

#[test]
fn bytes_that_were_changed() {
    let whole = sample();
    for at in 0..whole.len() {
        for value in [
            0,
            1,
            0x0f,
            0x7f,
            0x80,
            0xf0,
            0xff,
            whole[at] ^ 1,
            whole[at] ^ 0x10,
        ] {
            let mut changed = whole.clone();
            changed[at] = value;
            all_of_it(&changed);
        }
    }
    let mut seed = 0x9e37_79b9_u32;
    for _ in 0..20_000 {
        let mut changed = whole.clone();
        for _ in 0..3 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let at = usize::try_from(seed >> 8).unwrap() % changed.len();
            changed[at] = seed.to_le_bytes()[0];
        }
        all_of_it(&changed);
    }
}

#[test]
fn numbers_that_name_nothing() {
    let refused = |nodes: Vec<NodeOwned>| {
        let bytes = bytes(&with(nodes));
        all_of_it(&bytes);
        check(&bytes, Origin::Program, &units::TABLE)
            .unwrap_err()
            .to_string()
    };
    let mut orphan = reading("a", None);
    orphan.parent = Some(NodeIndex::new(u16::MAX));
    assert!(refused(vec![orphan]).starts_with("node 0 `a`: "));
    assert!(refused(vec![reading("a", Some(0))]).starts_with("node 0 `a`: "));
    assert!(refused(vec![reading("a", None), reading("b", Some(0))]).starts_with("node 1 `b`: "));
    let digits = Number {
        digits: i32::MIN,
        decimals: Count::new(255),
        unit: Some(UnitIndex::new(255)),
    };
    let field = |to, max| {
        node(
            "f",
            None,
            KindOwned::Field {
                to: UseIndex::new(to),
                min: None,
                max,
                step: None,
            },
        )
    };
    assert!(refused(vec![field(255, None)]).starts_with("node 0 `f`: "));
    assert!(refused(vec![field(0, Some(digits))]).starts_with("node 0 `f`: "));
}

#[test]
fn a_message_shows_no_hidden_characters() {
    let mut turned = reading("a", None);
    turned.id = "a\u{202e}b\u{0}\u{1b}[2J".repeat(8);
    let bytes = bytes(&with(vec![turned]));
    let message = check(&bytes, Origin::Program, &units::TABLE)
        .unwrap_err()
        .to_string();
    assert!(!message.chars().any(is_hidden), "{message:?}");
}
