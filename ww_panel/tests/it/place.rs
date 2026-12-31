//! Places in a grid and a free area.

use crate::build::{cell, node, points, reading, verdict, with};
use ww_panel::{Count, KindOwned, NodeOwned, Points, Position};

fn grid(columns: u8) -> NodeOwned {
    let columns = Count::new(columns);
    node("grid", None, KindOwned::Grid { columns })
}

fn free(width: u16, height: u16) -> NodeOwned {
    let (width, height) = (Points::new(width), Points::new(height));
    node("free", None, KindOwned::Free { width, height })
}

fn placed(id: &str, position: Option<Position>) -> NodeOwned {
    NodeOwned {
        position,
        ..reading(id, Some(0))
    }
}

fn says(nodes: Vec<NodeOwned>) -> String {
    verdict(&with(nodes)).err().unwrap_or_default()
}

#[test]
fn a_part_without_its_place_is_refused_by_its_id() {
    let needs = "a part of a grid needs its cell, and a part of a free area its place and size";
    let e = says(vec![
        grid(2),
        placed("first", cell(0, 0, 1, 1)),
        placed("volts", None),
    ]);
    assert_eq!(e, format!("node 2 `volts`: {needs}"));
    let e = says(vec![free(100, 100), placed("volts", None)]);
    assert_eq!(e, format!("node 1 `volts`: {needs}"));
}

#[test]
fn a_place_of_the_wrong_kind_is_refused() {
    let wrong = "its container has no such places";
    let section = node("s", None, KindOwned::Section);
    for (holder, position) in [
        (grid(2), points(0, 0, 1, 1)),
        (free(9, 9), cell(0, 0, 1, 1)),
        (section.clone(), cell(0, 0, 1, 1)),
        (section, points(0, 0, 1, 1)),
    ] {
        let e = says(vec![holder, placed("a", position)]);
        assert_eq!(e, format!("node 1 `a`: {wrong}"));
    }
    let mut top = reading("a", None);
    top.position = cell(0, 0, 1, 1);
    assert_eq!(says(vec![top]), format!("node 0 `a`: {wrong}"));
}

#[test]
fn a_part_stays_inside() {
    let outside = "node 1 `a`: it reaches out of its container";
    for position in [cell(3, 0, 1, 1), cell(2, 0, 2, 1), cell(255, 0, 24, 1)] {
        assert_eq!(says(vec![grid(3), placed("a", position)]), outside);
    }
    for position in [
        points(100, 0, 1, 1),
        points(0, 50, 1, 1),
        points(1, 0, 100, 1),
        points(u16::MAX, 0, u16::MAX, 1),
        points(0, u16::MAX, 1, u16::MAX),
    ] {
        assert_eq!(says(vec![free(100, 50), placed("a", position)]), outside);
    }
    assert_eq!(says(vec![grid(3), placed("a", cell(1, 511, 2, 1))]), "");
    assert_eq!(
        says(vec![free(100, 50), placed("a", points(0, 0, 100, 50))]),
        ""
    );
}

#[test]
fn a_part_has_a_size() {
    let empty = "node 1 `a`: it has no size";
    for position in [cell(0, 0, 0, 1), cell(0, 0, 1, 0)] {
        assert_eq!(says(vec![grid(3), placed("a", position)]), empty);
    }
    for position in [points(0, 0, 0, 1), points(0, 0, 1, 0)] {
        assert_eq!(says(vec![free(9, 9), placed("a", position)]), empty);
    }
}

#[test]
fn cells_are_not_shared_and_free_parts_may_overlap() {
    let two = |first, second| says(vec![grid(4), placed("a", first), placed("b", second)]);
    let taken = "node 2 `b`: another part has this cell of the grid already";
    assert_eq!(two(cell(0, 0, 2, 2), cell(1, 1, 1, 1)), taken);
    assert_eq!(two(cell(1, 1, 1, 1), cell(0, 0, 4, 4)), taken);
    assert_eq!(two(cell(0, 0, 2, 2), cell(2, 0, 2, 2)), "");
    assert_eq!(two(cell(0, 0, 2, 2), cell(0, 2, 2, 1)), "");
    let above = points(0, 0, 9, 9);
    assert_eq!(
        says(vec![free(9, 9), placed("a", above), placed("b", above)]),
        ""
    );
}
