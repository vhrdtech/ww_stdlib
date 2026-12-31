//! Compiles the panels of the mock device.

// --8<-- [start:build]
use std::path::Path;

fn main() {
    let out = std::env::var_os("OUT_DIR").expect("cargo sets it");
    for (name, constant) in [("fan", "FAN"), ("heater", "HEATER")] {
        let text = format!("panels/{name}.kdl");
        println!("cargo::rerun-if-changed={text}");
        let source = Path::new(&out).join(format!("{name}.rs"));
        if let Err(e) = ww_panel_kdl::compile_file(Path::new(&text), &source, constant) {
            println!("cargo::error={e}");
        }
    }
}
// --8<-- [end:build]
