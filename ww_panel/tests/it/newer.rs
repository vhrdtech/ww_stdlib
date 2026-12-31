//! Panels of a newer version, read by this one, and panels of this one read by an older one.
//!
//! [`next`] has the types as they may look after this version: a kind more, a container more, a field more at the end
//! of a node. [`before`] has the kinds without the grid and the free area.

use crate::build::{bytes, cell, node, panel, points, reading, with};
use exact_units::units;
use ww_api::shrink_wrap::{DeserializeShrinkWrapOwned, SerializeShrinkWrapOwned};
use ww_panel::{
    Count, Kind, KindOwned, NodeIndex, NodeOwned, Origin, PanelOwned, PanelReader, Points,
    UseIndex, WORDS, WordsVersion, check,
};

/// A panel with the fields of this version, for other kinds of nodes.
macro_rules! panel_with {
    ($($extra:tt)*) => {
        #[derive_shrink_wrap(owned(feature = "std"), derive(Clone, Debug, PartialEq))]
        pub struct Panel<'i> {
            pub id: &'i str,
            pub title: &'i str,
            pub help: &'i str,
            pub words: WordsVersion,
            pub nodes: RefVec<'i, Node<'i>>,
            pub uses: RefVec<'i, Use<'i>>,
            pub units: RefVec<'i, PanelUnit<'i>>,
        }

        #[derive_shrink_wrap(owned(feature = "std"), derive(Clone, Debug, PartialEq))]
        pub struct Node<'i> {
            pub id: &'i str,
            pub parent: Option<NodeIndex>,
            pub label: &'i str,
            pub help: &'i str,
            pub needs: WordsVersion,
            pub conditions: RefVec<'i, Condition<'i>>,
            pub position: Option<Position>,
            pub kind: Kind<'i>,
            $($extra)*
        }
    };
}

mod next {
    use ww_api::prelude::*;
    use ww_panel::{
        Condition, ConditionOwned, Count, Digit, NodeIndex, Number, PanelUnit, PanelUnitOwned,
        Position, Use, UseIndex, UseOwned, WordsVersion,
    };

    panel_with! {
        #[default = 0]
        pub glow: u8,
    }

    #[derive_shrink_wrap(owned(feature = "std"), derive(Clone, Debug, PartialEq), ww_repr = unib32)]
    pub enum Kind<'i> {
        Section,
        K1,
        K2,
        K3,
        Reading {
            of: UseIndex,
            digits: Option<Count<Digit, u8>>,
            warn_above: Option<Number>,
            warn_below: Option<Number>,
        },
        K5,
        K6,
        K7,
        K8,
        K9,
        K10,
        K11,
        K12,
        K13,
        K14,
        K15,
        K16,
        K17,
        Knob {
            to: UseIndex,
            scale: &'i str,
        },
        Carousel {
            turns: bool,
        },
    }
}

mod before {
    use ww_api::prelude::*;
    use ww_panel::{
        Condition, ConditionOwned, NodeIndex, PanelUnit, PanelUnitOwned, Position, Use, UseOwned,
        WordsVersion,
    };

    panel_with! {}

    #[derive_shrink_wrap(owned(feature = "std"), derive(Clone, Debug, PartialEq), ww_repr = unib32)]
    pub enum Kind<'i> {
        Section,
        K1,
        K2,
        Text { text: &'i str },
        K4,
        K5,
        K6,
        K7,
        K8,
        K9,
        K10,
        K11,
        K12,
        K13,
        K14,
        K15,
    }
}

fn next_node(id: &str, parent: Option<u16>, kind: next::KindOwned) -> next::NodeOwned {
    next::NodeOwned {
        id: id.to_owned(),
        parent: parent.map(NodeIndex::new),
        label: "Label".to_owned(),
        help: String::new(),
        needs: WORDS,
        conditions: Vec::new(),
        position: None,
        kind,
        glow: 7,
    }
}

fn next_reading() -> next::KindOwned {
    next::KindOwned::Reading {
        of: UseIndex::new(0),
        digits: None,
        warn_above: None,
        warn_below: None,
    }
}

fn next_panel(nodes: Vec<next::NodeOwned>) -> Vec<u8> {
    let PanelOwned {
        id,
        title,
        help,
        words,
        uses,
        units,
        ..
    } = panel();
    let panel = next::PanelOwned {
        id,
        title,
        help,
        words,
        nodes,
        uses,
        units,
    };
    panel.to_ww_bytes_owned().unwrap()
}

/// The ids of what is drawn, each with the id of the container that shows it.
fn drawn(bytes: &[u8], draws: impl Fn(&Kind<'_>) -> bool) -> Vec<(String, String)> {
    let reader = PanelReader::new(bytes).unwrap();
    let all: Vec<_> = reader.nodes().map(|n| n.unwrap().id).collect();
    let drawn = reader.drawn(|kind| draws(kind)).map(|drawn| {
        let drawn = drawn.unwrap();
        let container = drawn.container.map_or("", |at| all[usize::from(at.get())]);
        (drawn.node.id.to_owned(), container.to_owned())
    });
    drawn.collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect()
}

fn known(kind: &Kind<'_>) -> bool {
    !matches!(kind, Kind::Unknown(_))
}

#[test]
fn an_unknown_kind_is_skipped_and_the_rest_is_read() {
    let of = UseIndex::new(0);
    let knob = next::KindOwned::Knob {
        to: of,
        scale: "a long name of a scale".to_owned(),
    };
    let bytes = next_panel(vec![
        next_node("a", None, next_reading()),
        next_node("knob", None, knob),
        next_node("b", None, next_reading()),
    ]);
    check(&bytes, Origin::Program, &units::TABLE).unwrap();
    let nodes: Vec<_> = PanelReader::new(&bytes)
        .unwrap()
        .nodes()
        .map(Result::unwrap)
        .collect();
    assert_eq!(nodes.len(), 3);
    assert_eq!(nodes[1].id, "knob");
    assert_eq!(nodes[1].kind, Kind::Unknown(18));
    let understood: Vec<_> = nodes.iter().map(ww_panel::Node::is_understood).collect();
    assert_eq!(understood, [true, false, true]);
    assert!(matches!(nodes[2].kind, Kind::Reading { .. }));
    assert_eq!(drawn(&bytes, known), pairs(&[("a", ""), ("b", "")]));
    let whole = PanelOwned::from_ww_bytes_owned(&bytes).unwrap();
    assert_eq!(whole.nodes[2].id, "b");
}

#[test]
fn an_unknown_container_shows_its_children_where_it_stands() {
    let bytes = next_panel(vec![
        next_node("s", None, next::KindOwned::Section),
        next_node(
            "turning",
            Some(0),
            next::KindOwned::Carousel { turns: true },
        ),
        next_node("a", Some(1), next_reading()),
        next_node("inner", Some(1), next::KindOwned::Section),
        next_node("b", Some(3), next_reading()),
        next_node("c", Some(0), next_reading()),
    ]);
    check(&bytes, Origin::Program, &units::TABLE).unwrap();
    let expected = [
        ("s", ""),
        ("a", "s"),
        ("inner", "s"),
        ("b", "inner"),
        ("c", "s"),
    ];
    assert_eq!(drawn(&bytes, known), pairs(&expected));
}

fn board() -> PanelOwned {
    let columns = Count::new(2);
    let (width, height) = (Points::new(100), Points::new(50));
    let placed = |id: &str, parent, position| NodeOwned {
        position,
        ..reading(id, Some(parent))
    };
    with(vec![
        node("grid", None, KindOwned::Grid { columns }),
        placed("right", 0, cell(1, 0, 1, 1)),
        placed("left", 0, cell(0, 0, 1, 1)),
        node("free", None, KindOwned::Free { width, height }),
        placed("below", 3, points(0, 25, 100, 25)),
        placed("above", 3, points(0, 0, 100, 25)),
    ])
}

#[test]
fn an_older_reader_shows_a_grid_and_a_free_area_in_order() {
    let bytes = bytes(&board());
    let old = before::PanelOwned::from_ww_bytes_owned(&bytes).unwrap();
    let kinds: Vec<_> = old
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.parent.map(NodeIndex::get)))
        .collect();
    let expected = [
        ("grid", None),
        ("right", Some(0)),
        ("left", Some(0)),
        ("free", None),
        ("below", Some(3)),
        ("above", Some(3)),
    ];
    assert_eq!(kinds, expected);
    assert_eq!(old.nodes[0].kind, before::KindOwned::Unknown(16));
    assert_eq!(old.nodes[3].kind, before::KindOwned::Unknown(17));

    // what such a reader draws, with the containers it doesn't know left out
    let order = [("right", ""), ("left", ""), ("below", ""), ("above", "")];
    let draws = |kind: &Kind<'_>| !matches!(kind, Kind::Grid { .. } | Kind::Free { .. });
    assert_eq!(drawn(&bytes, draws), pairs(&order));
}

#[test]
fn a_panel_from_before_a_field_was_added_reads_with_its_default() {
    let bytes = bytes(&with(vec![reading("a", None)]));
    let read = next::PanelOwned::from_ww_bytes_owned(&bytes).unwrap();
    assert_eq!((read.nodes[0].id.as_str(), read.nodes[0].glow), ("a", 0));
}

#[test]
fn a_part_that_needs_newer_words_is_not_understood() {
    let mut newer = reading("a", None);
    newer.needs = WordsVersion(WORDS.0 + 1);
    let bytes = bytes(&with(vec![newer]));
    check(&bytes, Origin::Program, &units::TABLE).unwrap();
    let node = PanelReader::new(&bytes)
        .unwrap()
        .nodes()
        .next()
        .unwrap()
        .unwrap();
    assert!(!node.is_understood());
}
