//! What a build script gets.

use ww_panel::PanelHash;
use ww_panel_kdl::{Origin, compile, compile_file};

/// A folder of this test alone, below the build folder.
fn scratch(test: &str) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const TEXT: &str = "panel p title=\"A \\\"P\\\"\" words=1 {
    reading v of=\"self.voltage\" label=\"Voltage\"
}
";

#[test]
fn a_constant_for_firmware() {
    let dir = scratch("constant");
    let (from, to) = (dir.join("p.kdl"), dir.join("p.rs"));
    std::fs::write(&from, TEXT).unwrap();
    let compiled = compile_file(&from, &to, "SUPPLY").unwrap();
    assert_eq!(compiled, compile(TEXT, Origin::Device).unwrap());
    assert_eq!(compiled.hash, PanelHash::of(&compiled.bytes));
    let source = std::fs::read_to_string(&to).unwrap();
    assert!(
        source.contains("pub static SUPPLY: ww_panel::StoredPanel"),
        "{source}"
    );
    assert!(source.contains("title: \"A \\\"P\\\"\""), "{source}");
    assert!(
        source.contains(&format!("bytes: &{:?}", compiled.bytes)),
        "{source}"
    );
}

#[test]
fn an_error_names_the_file_and_the_line() {
    let dir = scratch("error");
    let from = dir.join("p.kdl");
    std::fs::write(&from, TEXT.replace("label", "caption")).unwrap();
    let e = compile_file(&from, &dir.join("p.rs"), "P")
        .unwrap_err()
        .to_string();
    let expected = format!(
        "{}: line 2, column 33: `caption` has no meaning here",
        from.display()
    );
    assert!(e.starts_with(&expected), "{e}");
    let missing = dir.join("none.kdl");
    let e = compile_file(&missing, &dir.join("p.rs"), "P")
        .unwrap_err()
        .to_string();
    assert!(e.starts_with(&missing.display().to_string()), "{e}");
}
