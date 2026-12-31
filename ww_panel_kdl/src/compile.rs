//! [`compile`] and [`compile_file`]: a text to the bytes that are sent or stored.

use crate::read::read;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use ww_api::shrink_wrap::SerializeShrinkWrapOwned;
use ww_kdl::LineError;
use ww_panel::{Origin, PanelHash, PanelOwned};

/// A panel ready to be sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Compiled {
    /// The panel.
    pub panel: PanelOwned,
    /// Its description.
    pub bytes: Vec<u8>,
    /// The hash of `bytes`.
    pub hash: PanelHash,
}

/// Why a panel file was not compiled.
#[derive(Debug, thiserror::Error)]
pub enum CompileError {
    /// The text is wrong.
    #[error("{}: {error}", path.display())]
    Text {
        /// The file.
        path: PathBuf,
        /// What is wrong, and in which line.
        #[source]
        error: LineError,
    },
    /// The file can't be read, or the constant can't be written.
    #[error("{}: {error}", path.display())]
    File {
        /// The file.
        path: PathBuf,
        /// What the system says.
        #[source]
        error: std::io::Error,
    },
}

/// Reads the text of a panel from `origin` and encodes it.
///
/// # Panics
///
/// Never for a panel that [`read`] took: its check encoded it already.
pub fn compile(text: &str, origin: Origin) -> Result<Compiled, LineError> {
    let panel = read(text, origin)?;
    let bytes = panel
        .to_ww_bytes_owned()
        .expect("the panel was encoded for its check already");
    Ok(Compiled {
        hash: PanelHash::of(&bytes),
        panel,
        bytes,
    })
}

/// Compiles the panel file `from` of a device and writes `static NAME: ww_panel::StoredPanel` to `to`, for a build
/// script. The error names the file and the line.
pub fn compile_file(from: &Path, to: &Path, name: &str) -> Result<Compiled, CompileError> {
    let file = |path: &Path| {
        let path = path.to_owned();
        |error| CompileError::File { path, error }
    };
    let text = std::fs::read_to_string(from).map_err(file(from))?;
    let compiled = compile(&text, Origin::Device).map_err(|error| CompileError::Text {
        path: from.to_owned(),
        error,
    })?;
    std::fs::write(to, compiled.constant(name)).map_err(file(to))?;
    Ok(compiled)
}

impl Compiled {
    /// The Rust source of `pub static NAME: ww_panel::StoredPanel`.
    #[must_use]
    pub fn constant(&self, name: &str) -> String {
        let mut out = String::new();
        let (id, title) = (&self.panel.id, &self.panel.title);
        write!(
            out,
            "/// The panel `{id}`.\npub static {name}: ww_panel::StoredPanel = ww_panel::StoredPanel {{\n    \
             id: {id:?},\n    title: {title:?},\n    hash: ww_panel::PanelHash({:?}),\n    bytes: &{:?},\n}};\n",
            self.hash.0, self.bytes
        )
        .expect("a String takes everything");
        out
    }
}
