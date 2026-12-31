//! The check and both walks of the reader over the same bytes. The fuzz target `panel-bytes` uses this file too.

use exact_units::units;
use ww_panel::{Origin, PanelReader, UseIndex, check};

/// Whatever the bytes are, the check and the reader end. Returns whether the check for a program took them.
///
/// # Panics
/// When a walk of firmware and the walk of whole nodes disagree, or the check takes bytes that can't be read.
pub fn all_of_it(bytes: &[u8]) -> bool {
    let checked = [Origin::Program, Origin::Device].map(|origin| {
        let checked = check(bytes, origin, &units::TABLE);
        checked.map_err(|e| e.to_string().len()).is_ok()
    });
    let Ok(reader) = PanelReader::new(bytes) else {
        assert_eq!(checked, [false; 2]);
        return false;
    };
    // a walk of firmware decodes only what it looks at, and agrees with the whole nodes
    let mut readable = true;
    let mut whole = reader.nodes();
    for drawn in reader.drawn(|_| true) {
        // both walks end at the first node that can't be read, a walk of firmware at a later one or never
        let Some(node) = whole.next() else {
            assert!(!readable);
            continue;
        };
        readable &= node.is_ok();
        let Ok(drawn) = drawn else {
            assert!(node.is_err());
            continue;
        };
        let stored = drawn.node;
        assert_eq!(stored.node().is_ok(), node.is_ok());
        if let Ok(node) = node {
            assert_eq!((stored.id, stored.parent), (node.id, node.parent));
            assert_eq!(
                (stored.label(), stored.help()),
                (Ok(node.label), Ok(node.help))
            );
            assert_eq!(stored.needs(), Ok(node.needs));
            assert_eq!(stored.position(), Ok(node.position));
            assert_eq!(stored.kind(), Ok(node.kind.clone()));
            assert_eq!(stored.conditions().unwrap().count(), node.conditions.len());
            assert_eq!(stored.is_understood(), node.is_understood());
        }
    }
    for (at, used) in (0..=255).zip(reader.uses()) {
        let kind = reader.used_kind(UseIndex::new(at));
        // the id and the help are only passed there, so it may read a kind where the whole entry has a broken text
        assert!(used.is_err() || kind == used.map(|used| Some(used.kind)));
    }
    let uses = reader.uses().filter(Result::is_err).count();
    let units = reader.units().filter(Result::is_err).count();
    assert!((readable && uses + units == 0) || checked == [false; 2]);
    let [by_a_program, _] = checked;
    by_a_program
}
