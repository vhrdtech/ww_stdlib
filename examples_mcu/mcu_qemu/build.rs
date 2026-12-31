use std::env;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

fn main() {
    // Put the linker script somewhere the linker can find it
    let out = &PathBuf::from(env::var_os("OUT_DIR").unwrap());
    File::create(out.join("memory.x"))
        .unwrap()
        .write_all(include_bytes!("memory.x"))
        .unwrap();
    println!("cargo:rustc-link-search={}", out.display());

    // Only re-run the build script when memory.x is changed,
    // instead of when any part of the source code changes.
    println!("cargo:rerun-if-changed=memory.x");
    #[cfg(feature = "panel")]
    panels(out);
}

/// The panels of `qemu-panel-reader`, as constants.
#[cfg(feature = "panel")]
fn panels(out: &std::path::Path) {
    use ww_panel_kdl::{Origin, compile};
    let constant = |name, nodes| {
        // more bytes than a device may serve: from a program they are fine
        let compiled = compile(&panel(nodes), Origin::Program).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(compiled.panel.nodes.len(), nodes);
        compiled.constant(name)
    };
    let source = constant("SMALL", 20) + &constant("LARGE", 500);
    std::fs::write(out.join("panels.rs"), source).unwrap();
}

/// A panel of so many nodes: sections in sections, six levels in all, with ten readings in the last.
#[cfg(feature = "panel")]
fn panel(nodes: usize) -> String {
    let mut text = String::from(
        "panel p title=\"P\" words=1 {\n uses {\n device psu api=\"ww_power_supply\"\n }\n",
    );
    let mut left = nodes;
    while left > 0 {
        let sections = left.min(5);
        for _ in 0..sections {
            text += &format!("section s{left} title=\"Section\" {{\n");
            left -= 1;
        }
        for _ in 0..left.min(10) {
            text += &format!(
                "reading r{left} of=\"psu.output.v{}\" label=\"Reading\" warn-above=(V)2.5 {{\n",
                left % 8
            );
            text += "off-when \"psu.output.enabled\" is=#false why=\"It is off\"\n}\n";
            left -= 1;
        }
        text += &"}\n".repeat(sections);
    }
    text + "}\n"
}
