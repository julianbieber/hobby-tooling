//! Research files for hobby tasks: answering a question so that every claim traces to
//! a fetched source, and finding the answer again from any project. The index is
//! written only by this crate, so every reader shares one definition of it.

pub mod card;
pub mod focus;
pub mod index;
pub mod layout;
pub mod lock;
pub mod marks;
pub mod store;

pub use index::{Card, Filter, Index, Related, SCHEMA_VERSION, Symbol, SymbolKind};
pub use layout::Layout;
pub use marks::{retract, set_tags};

use std::fmt;

/// What went wrong, sorted by what a caller does about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The card, directory or file named does not exist.
    NotFound(String),
    /// The input was refused: a malformed tag, an empty reason, a directory that is not
    /// this task's.
    Invalid(String),
    /// Anything else: I/O, SQLite, the network.
    Failed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(m) | Self::Invalid(m) | Self::Failed(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Failed(e.to_string())
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Failed(format!("index: {e}"))
    }
}
