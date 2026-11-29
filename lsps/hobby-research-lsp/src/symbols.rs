//! The research-card symbols an editor lists, from the research index.

use std::path::Path;
use std::time::Duration;

use hresearch::{Index, Layout, Symbol, SymbolKind as Kind};
use tower_lsp::lsp_types::{Location, Position, Range, SymbolInformation, SymbolKind, Url};

const QUERY_TIMEOUT: Duration = Duration::from_secs(5);

/// The research-card symbols matching `query`, ranked for a session whose workspace is
/// `root`. Empty when the index cannot be opened or the query takes longer than five
/// seconds; never an error.
pub async fn query(root: Option<&Path>, query: &str) -> Vec<SymbolInformation> {
    let cwd = root
        .map(Path::to_path_buf)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let query = query.to_string();
    let work = tokio::task::spawn_blocking(move || lookup(&cwd, &query));
    match tokio::time::timeout(QUERY_TIMEOUT, work).await {
        Ok(Ok(symbols)) => symbols,
        _ => Vec::new(),
    }
}

fn lookup(cwd: &Path, query: &str) -> Vec<SymbolInformation> {
    Index::open(&Layout::from_env())
        .and_then(|index| index.symbols(query, cwd))
        .map(|symbols| symbols.into_iter().filter_map(symbol).collect())
        .unwrap_or_default()
}

fn kind(kind: Kind) -> SymbolKind {
    match kind {
        Kind::File => SymbolKind::FILE,
        Kind::Struct => SymbolKind::STRUCT,
        Kind::Enum => SymbolKind::ENUM,
        Kind::Interface => SymbolKind::INTERFACE,
        Kind::Function => SymbolKind::FUNCTION,
        Kind::Package => SymbolKind::PACKAGE,
        Kind::Constant => SymbolKind::CONSTANT,
    }
}

#[expect(
    deprecated,
    reason = "SymbolInformation can only be built with its deprecated field spelled out"
)]
fn symbol(s: Symbol) -> Option<SymbolInformation> {
    let position = Position::new(s.line, 0);
    Some(SymbolInformation {
        name: s.name,
        kind: kind(s.kind),
        tags: None,
        deprecated: None,
        location: Location::new(
            Url::from_file_path(&s.path).ok()?,
            Range::new(position, position),
        ),
        container_name: Some(s.container),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn one(k: Kind, line: u32, path: &str) -> Option<SymbolInformation> {
        symbol(Symbol {
            name: "X".into(),
            kind: k,
            path: PathBuf::from(path),
            line,
            container: "p/t bevy@0.19.1 current".into(),
        })
    }

    #[test]
    fn kinds_map() {
        for (k, want) in [
            (Kind::File, SymbolKind::FILE),
            (Kind::Struct, SymbolKind::STRUCT),
            (Kind::Enum, SymbolKind::ENUM),
            (Kind::Interface, SymbolKind::INTERFACE),
            (Kind::Function, SymbolKind::FUNCTION),
            (Kind::Constant, SymbolKind::CONSTANT),
            (Kind::Package, SymbolKind::PACKAGE),
        ] {
            assert_eq!(one(k, 0, "/tmp/card.hresearch").unwrap().kind, want);
        }
    }

    #[test]
    fn line_lands_in_range_and_container_is_kept() {
        let s = one(Kind::Struct, 7, "/tmp/card.hresearch").unwrap();
        assert_eq!(s.location.range.start, Position::new(7, 0));
        assert_eq!(s.location.uri.path(), "/tmp/card.hresearch");
        assert_eq!(s.container_name.as_deref(), Some("p/t bevy@0.19.1 current"));
    }

    #[test]
    fn a_relative_path_is_dropped() {
        assert!(one(Kind::File, 0, "card.hresearch").is_none());
    }
}
