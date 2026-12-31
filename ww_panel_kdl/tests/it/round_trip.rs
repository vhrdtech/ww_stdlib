//! Text to bytes and back, unchanged.

use ww_api::shrink_wrap::{DeserializeShrinkWrapOwned, Error, SerializeShrinkWrap};
use ww_panel::{
    KindOwned, NodeOwned, PanelOwned, PanelReader, PanelUnitOwned, UseKindOwned, UseOwned,
};
use ww_panel_kdl::{Origin, compile, write};

pub(crate) const SUPPLY: &str = include_str!("../../panels/supply.kdl");
pub(crate) const BOARD: &str = include_str!("../../panels/board.kdl");

fn there_and_back(text: &str) {
    let compiled = compile(text, Origin::Program).unwrap_or_else(|e| panic!("{e}"));
    let from_bytes = PanelOwned::from_ww_bytes_owned(&compiled.bytes).unwrap();
    assert_eq!(from_bytes, compiled.panel);
    let back = write(&from_bytes).unwrap();
    assert_eq!(back, text);
    assert_eq!(compile(&back, Origin::Program).unwrap(), compiled);
}

#[test]
fn the_supply_panel_comes_back_unchanged() {
    there_and_back(SUPPLY);
}

#[test]
fn every_word_comes_back_unchanged() {
    there_and_back(BOARD);
}

#[test]
fn a_description_stays_small() {
    let bytes = compile(SUPPLY, Origin::Program).unwrap().bytes;
    assert!(bytes.len() < 1024, "{} B", bytes.len());
}

/// The owned form of an entry that was read in place, by way of its bytes.
fn owned<B: SerializeShrinkWrap, O: DeserializeShrinkWrapOwned>(entry: Result<B, Error>) -> O {
    let mut buf = [0; 1024];
    O::from_ww_bytes_owned(entry.unwrap().to_ww_bytes(&mut buf).unwrap()).unwrap()
}

#[test]
fn the_reader_gives_what_the_whole_panel_holds() {
    for text in [SUPPLY, BOARD] {
        let compiled = compile(text, Origin::Program).unwrap();
        let reader = PanelReader::new(&compiled.bytes).unwrap();
        let head = reader.head().unwrap();
        assert_eq!(head.id, compiled.panel.id);
        assert_eq!(head.title, compiled.panel.title);
        assert_eq!(head.help, compiled.panel.help);
        assert_eq!(head.words, compiled.panel.words);
        let nodes: Vec<NodeOwned> = reader.nodes().map(owned).collect();
        assert_eq!(nodes, compiled.panel.nodes);
        let uses: Vec<UseOwned> = reader.uses().map(owned).collect();
        assert_eq!(uses, compiled.panel.uses);
        let units: Vec<PanelUnitOwned> = reader.units().map(owned).collect();
        assert_eq!(units, compiled.panel.units);
    }
}

#[test]
fn a_device_item_is_listed_once_after_the_declared_entries() {
    let panel = compile(SUPPLY, Origin::Program).unwrap().panel;
    let items: Vec<_> = panel
        .uses
        .iter()
        .map(|entry| match &entry.kind {
            UseKindOwned::Item { path, .. } => path.as_str(),
            _ => "",
        })
        .collect();
    let expected = [
        "",
        "",
        "",
        "",
        "",
        "output.voltage",
        "output.current_limit",
        "output.enabled",
        "output.measured_voltage",
        "output.measured_current",
    ];
    assert_eq!(items, expected);
    let button = panel.nodes.last().unwrap();
    assert_eq!(button.conditions[0].of.get(), 7);
}

#[test]
fn numbers_keep_their_digits() {
    let text = "panel p title=\"P\" words=1 {
    uses {
        value v unit=V help=\"A value\"
    }
    field a to=v label=\"A\" min=(V)-1.50 max=(mV)2_500
}
";
    let panel = compile(text, Origin::Program).unwrap().panel;
    let KindOwned::Field {
        min: Some(min),
        max: Some(max),
        ..
    } = &panel.nodes[0].kind
    else {
        panic!("{:?}", panel.nodes);
    };
    assert_eq!((min.digits, min.decimals.get()), (-150, 2));
    assert_eq!((max.digits, max.decimals.get()), (2_500, 0));
    assert!(write(&panel).unwrap().contains("min=(V)-1.50 max=(mV)2500"));
}
