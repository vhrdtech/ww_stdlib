//! Panels as KDL 2.0 text (STD-154): text to the types of `ww_panel` and back, with the line of each error.
//!
//! [`read`] gives a checked [`PanelOwned`], [`write()`] gives its text. [`compile`] turns a text into the bytes that a
//! program sends, and [`compile_file`] writes them as a constant for firmware from a build script:
//!
//! ```no_run
//! // build.rs
//! let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
//! println!("cargo:rerun-if-changed=panels/supply.kdl");
//! ww_panel_kdl::compile_file("panels/supply.kdl".as_ref(), &out.join("supply.rs"), "SUPPLY").unwrap();
//! ```
//!
//! ```ignore
//! // main.rs: `static SUPPLY: ww_panel::StoredPanel`
//! include!(concat!(env!("OUT_DIR"), "/supply.rs"));
//! ```

mod compile;
mod read;
mod words;
mod write;

pub use compile::{CompileError, Compiled, compile, compile_file};
pub use read::{read, read_with};
pub use write::{WriteError, write};
pub use ww_kdl::{LineError, Units};
pub use ww_panel::{Origin, PanelOwned};
