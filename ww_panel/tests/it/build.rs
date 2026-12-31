//! Panels built by hand.

use exact_units::{Prefix, SIExprOwned, Unit, units};
use ww_api::shrink_wrap::SerializeShrinkWrapOwned;
use ww_panel::{
    Count, KindOwned, NodeIndex, NodeOwned, Origin, PanelError, PanelOwned, PanelUnitOwned, Points,
    Position, UseIndex, UseKindOwned, UseOwned, ValueType, WORDS, check,
};

/// A panel without nodes. It uses the value `v` in volts.
pub(crate) fn panel() -> PanelOwned {
    PanelOwned {
        id: "p".to_owned(),
        title: "P".to_owned(),
        help: String::new(),
        words: WORDS,
        nodes: Vec::new(),
        uses: vec![entry(
            "v",
            UseKindOwned::Value {
                holds: ValueType::Number,
                unit: Some(ww_panel::UnitIndex::new(0)),
            },
        )],
        units: vec![volt("V")],
    }
}

pub(crate) fn volt(symbol: &str) -> PanelUnitOwned {
    let id = units::Volt::EXPR.def().unwrap().id;
    PanelUnitOwned {
        symbol: symbol.to_owned(),
        prefix: Prefix::Unit,
        unit: SIExprOwned::Ref(id.into()),
        scale: None,
    }
}

pub(crate) fn entry(id: &str, kind: UseKindOwned) -> UseOwned {
    UseOwned {
        id: id.to_owned(),
        help: "Help".to_owned(),
        kind,
    }
}

pub(crate) fn node(id: &str, parent: Option<u16>, kind: KindOwned) -> NodeOwned {
    NodeOwned {
        id: id.to_owned(),
        parent: parent.map(NodeIndex::new),
        label: "Label".to_owned(),
        help: String::new(),
        needs: WORDS,
        conditions: Vec::new(),
        position: None,
        kind,
    }
}

/// A reading of the value `v`.
pub(crate) fn reading(id: &str, parent: Option<u16>) -> NodeOwned {
    let of = UseIndex::new(0);
    let kind = KindOwned::Reading {
        of,
        digits: None,
        warn_above: None,
        warn_below: None,
    };
    node(id, parent, kind)
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "it fills the optional position of a node"
)]
pub(crate) fn cell(column: u8, row: u16, columns: u8, rows: u16) -> Option<Position> {
    Some(Position::Cell {
        column: ww_panel::Index::new(column),
        row: ww_panel::Index::new(row),
        columns: Count::new(columns),
        rows: Count::new(rows),
    })
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "it fills the optional position of a node"
)]
pub(crate) fn points(x: u16, y: u16, width: u16, height: u16) -> Option<Position> {
    Some(Position::Points {
        x: Points::new(x),
        y: Points::new(y),
        width: Points::new(width),
        height: Points::new(height),
    })
}

pub(crate) fn with(nodes: Vec<NodeOwned>) -> PanelOwned {
    PanelOwned { nodes, ..panel() }
}

pub(crate) fn bytes(panel: &PanelOwned) -> Vec<u8> {
    panel.to_ww_bytes_owned().unwrap()
}

/// What the check says of a panel of a program: nothing, or its message.
pub(crate) fn verdict(panel: &PanelOwned) -> Result<(), String> {
    verdict_from(panel, Origin::Program)
}

pub(crate) fn verdict_from(panel: &PanelOwned, origin: Origin) -> Result<(), String> {
    let bytes = bytes(panel);
    check(&bytes, origin, &units::TABLE).map_err(|e: PanelError<'_>| e.to_string())
}
