//! `path_lsp`: a language server whose one capability is goto-definition on a
//! filesystem path written anywhere in a buffer, with an optional `:line:col`
//! or `#Symbol` suffix, resolved against the buffer's directory and then the
//! workspace root.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use parking_lot::Mutex;
use tower_lsp::jsonrpc::Result;
use tower_lsp::lsp_types::*;
use tower_lsp::{LanguageServer, LspService, Server};

struct Backend {
    /// The first workspace root the editor announced at `initialize`, used as a
    /// fallback base for relative paths that don't resolve against the current
    /// file's directory.
    workspace_root: OnceLock<PathBuf>,
    documents: Mutex<HashMap<Url, String>>,
}

impl Backend {
    fn new() -> Self {
        Self {
            workspace_root: OnceLock::new(),
            documents: Mutex::new(HashMap::new()),
        }
    }

    fn definition_at(&self, uri: &Url, pos: Position) -> Option<Location> {
        let text = self.documents.lock().get(uri).cloned();
        let text = text.or_else(|| {
            uri.to_file_path()
                .ok()
                .and_then(|p| fs::read_to_string(p).ok())
        })?;

        let current_dir = uri
            .to_file_path()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        [link_target_at(&text, pos), path_token_at(&text, pos)]
            .into_iter()
            .flatten()
            .find_map(|token| self.locate(&token, current_dir.as_deref()))
    }

    fn locate(&self, token: &str, current_dir: Option<&Path>) -> Option<Location> {
        let (path, symbol) = match token.split_once('#') {
            Some((path, symbol)) => (path, Some(symbol)),
            None => (token, None),
        };
        let (raw, line, col) = split_suffix(path);
        if raw.is_empty() {
            return None;
        }
        let target = resolve(
            raw,
            current_dir,
            self.workspace_root.get().map(PathBuf::as_path),
        )?;

        let target_uri = Url::from_file_path(&target).ok()?;
        let declared = symbol.and_then(|name| {
            let source = fs::read_to_string(&target).ok()?;
            declaration_of(&source, name)
        });
        let position = declared.unwrap_or(Position {
            line: line.map(|l| l.saturating_sub(1)).unwrap_or(0),
            character: col.map(|c| c.saturating_sub(1)).unwrap_or(0),
        });
        Some(Location {
            uri: target_uri,
            range: Range {
                start: position,
                end: position,
            },
        })
    }
}

fn declaration_of(source: &str, name: &str) -> Option<Position> {
    const KEYWORDS: [&str; 9] = [
        "struct", "enum", "union", "trait", "type", "fn", "const", "static", "mod",
    ];
    source.lines().enumerate().find_map(|(index, line)| {
        if line.trim_start().starts_with("//") {
            return None;
        }
        let words: Vec<&str> = line
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .filter(|word| !word.is_empty())
            .collect();
        let declares = words.windows(2).any(
            |pair| matches!(pair, [keyword, word] if KEYWORDS.contains(keyword) && *word == name),
        );
        if !declares {
            return None;
        }
        let (before, _) = line.split_once(name)?;
        Some(Position {
            line: u32::try_from(index).ok()?,
            character: u32::try_from(before.chars().count()).ok()?,
        })
    })
}

fn link_target_at(text: &str, pos: Position) -> Option<String> {
    let line = text.lines().nth(usize::try_from(pos.line).ok()?)?;
    let cursor = usize::try_from(pos.character).ok()?;
    let mut offset = 0;
    let mut rest = line;
    while let Some((before, after)) = rest.split_once('[') {
        let start = offset + before.chars().count();
        if let Some((label, tail)) = after.split_once("](")
            && !label.contains('[')
            && let Some((target, _)) = tail.split_once(')')
        {
            let end = start + label.chars().count() + target.chars().count() + 3;
            if (start..=end).contains(&cursor) {
                return Some(target.to_string());
            }
        }
        offset = start + 1;
        rest = after;
    }
    None
}

/// Walk left and right from the cursor over path-like characters, returning the
/// whole token. Stops at whitespace, quotes, and common delimiters so a path
/// embedded in prose or a markdown link stays whole. Paths containing spaces are
/// not supported.
fn path_token_at(text: &str, pos: Position) -> Option<String> {
    let line = text.lines().nth(usize::try_from(pos.line).ok()?)?;
    let chars: Vec<char> = line.chars().collect();
    let cursor = usize::try_from(pos.character)
        .unwrap_or(usize::MAX)
        .min(chars.len().saturating_sub(1));
    let (before, after) = chars.split_at_checked(cursor)?;
    if !after.first().copied().is_some_and(is_path_char) {
        return None;
    }
    let head = before
        .iter()
        .rev()
        .take_while(|c| is_path_char(**c))
        .count();
    let token = before
        .iter()
        .skip(before.len() - head)
        .chain(after.iter().take_while(|c| is_path_char(**c)))
        .collect();
    Some(token)
}

fn is_path_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '/' | '.' | '-' | '_' | '~' | '@' | '+' | ':' | '#')
}

/// Split a `path:line:col` token into its path and optional 1-based line/column.
/// Trailing all-digit `:`-segments (at most two) are treated as a position;
/// everything else stays part of the path. A bare trailing `:` is trimmed.
fn split_suffix(token: &str) -> (&str, Option<u32>, Option<u32>) {
    let mut path = token;
    let mut nums: Vec<u32> = Vec::new();
    while nums.len() < 2
        && let Some((head, tail)) = path.rsplit_once(':')
        && let Ok(n) = tail.parse::<u32>()
    {
        nums.push(n);
        path = head;
    }
    nums.reverse();
    (
        path.trim_end_matches(':'),
        nums.first().copied(),
        nums.get(1).copied(),
    )
}

fn expand_tilde_with(s: &str, home: &str) -> String {
    if s == "~" {
        home.to_string()
    } else if let Some(rest) = s.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else {
        s.to_string()
    }
}

fn expand_tilde(s: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) => expand_tilde_with(s, &home),
        Err(_) => s.to_string(),
    }
}

/// Resolve `raw` to the first existing path: absolute paths as-is, relative
/// paths against the current file's directory then the workspace root.
fn resolve(raw: &str, current_dir: Option<&Path>, workspace: Option<&Path>) -> Option<PathBuf> {
    let expanded = expand_tilde(raw);
    let p = Path::new(&expanded);
    let mut candidates: Vec<PathBuf> = Vec::new();
    if p.is_absolute() {
        candidates.push(p.to_path_buf());
    } else {
        if let Some(dir) = current_dir {
            candidates.push(dir.join(p));
        }
        if let Some(ws) = workspace {
            candidates.push(ws.join(p));
        }
    }
    candidates
        .into_iter()
        .find(|c| c.exists())
        .and_then(|c| c.canonicalize().ok())
}

#[tower_lsp::async_trait]
impl LanguageServer for Backend {
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        // Prefer the first workspace folder, then the deprecated root_uri, then root_path.
        let root = params
            .workspace_folders
            .as_ref()
            .and_then(|folders| folders.first())
            .and_then(|f| f.uri.to_file_path().ok())
            .or_else(|| params.root_uri.as_ref().and_then(|u| u.to_file_path().ok()))
            .or_else(|| {
                #[expect(
                    deprecated,
                    reason = "root_path is the last fallback, for clients that send neither workspace folders nor root_uri"
                )]
                params.root_path.clone().map(PathBuf::from)
            });
        if let Some(root) = root {
            let _ = self.workspace_root.set(root);
        }

        Ok(InitializeResult {
            capabilities: ServerCapabilities {
                text_document_sync: Some(TextDocumentSyncCapability::Kind(
                    TextDocumentSyncKind::FULL,
                )),
                definition_provider: Some(OneOf::Left(true)),
                ..Default::default()
            },
            server_info: Some(ServerInfo {
                name: "path_lsp".to_string(),
                version: Some(env!("CARGO_PKG_VERSION").to_string()),
            }),
        })
    }

    async fn initialized(&self, _: InitializedParams) {}

    async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        self.documents
            .lock()
            .insert(params.text_document.uri, params.text_document.text);
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        if let Some(change) = params.content_changes.into_iter().next_back() {
            self.documents
                .lock()
                .insert(params.text_document.uri, change.text);
        }
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        self.documents.lock().remove(&params.text_document.uri);
    }

    async fn goto_definition(
        &self,
        params: GotoDefinitionParams,
    ) -> Result<Option<GotoDefinitionResponse>> {
        let uri = params.text_document_position_params.text_document.uri;
        let pos = params.text_document_position_params.position;
        Ok(self
            .definition_at(&uri, pos)
            .map(GotoDefinitionResponse::Scalar))
    }
}

/// Speak the protocol over stdin and stdout until the client disconnects.
pub async fn serve_stdio() {
    let (service, socket) = LspService::new(|_client| Backend::new());
    Server::new(tokio::io::stdin(), tokio::io::stdout(), socket)
        .serve(service)
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(line: u32, character: u32) -> Position {
        Position { line, character }
    }

    #[test]
    fn token_at_cursor_in_prose() {
        let text = "see ./src/main.rs for details";
        // cursor on the "m" of main
        let tok = path_token_at(text, pos(0, 10));
        assert_eq!(tok.as_deref(), Some("./src/main.rs"));
    }

    #[test]
    fn token_stops_at_quotes_and_parens() {
        let text = "[link](./docs/readme.md) and \"~/notes.txt\"";
        assert_eq!(
            path_token_at(text, pos(0, 9)).as_deref(),
            Some("./docs/readme.md")
        );
        assert_eq!(
            path_token_at(text, pos(0, 32)).as_deref(),
            Some("~/notes.txt")
        );
    }

    #[test]
    fn token_includes_line_col_suffix() {
        let text = "at src/main.rs:42:10 boom";
        assert_eq!(
            path_token_at(text, pos(0, 5)).as_deref(),
            Some("src/main.rs:42:10")
        );
    }

    #[test]
    fn token_none_on_whitespace() {
        let text = "a   b";
        assert_eq!(path_token_at(text, pos(0, 2)), None);
    }

    #[test]
    fn token_at_end_of_word_steps_back() {
        let text = "file.rs";
        // cursor one past the last char
        assert_eq!(path_token_at(text, pos(0, 7)).as_deref(), Some("file.rs"));
    }

    #[test]
    fn suffix_line_and_col() {
        assert_eq!(
            split_suffix("src/main.rs:42:10"),
            ("src/main.rs", Some(42), Some(10))
        );
    }

    #[test]
    fn suffix_line_only() {
        assert_eq!(
            split_suffix("src/main.rs:42"),
            ("src/main.rs", Some(42), None)
        );
    }

    #[test]
    fn suffix_none() {
        assert_eq!(split_suffix("src/main.rs"), ("src/main.rs", None, None));
    }

    #[test]
    fn suffix_trailing_colon_trimmed() {
        assert_eq!(split_suffix("src/main.rs:"), ("src/main.rs", None, None));
    }

    #[test]
    fn suffix_non_numeric_kept_in_path() {
        // A scheme-like prefix must not be mistaken for a position.
        assert_eq!(split_suffix("http://x"), ("http://x", None, None));
    }

    #[test]
    fn suffix_caps_at_two_numbers() {
        // Only the last two numeric segments are a position; the rest stays path.
        assert_eq!(split_suffix("a:1:2:3"), ("a:1", Some(2), Some(3)));
    }

    #[test]
    fn tilde_expansion() {
        assert_eq!(expand_tilde_with("~", "/home/me"), "/home/me");
        assert_eq!(
            expand_tilde_with("~/notes.txt", "/home/me"),
            "/home/me/notes.txt"
        );
        assert_eq!(expand_tilde_with("./rel", "/home/me"), "./rel");
    }

    #[test]
    fn resolve_absolute() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        fs::write(&file, "x").unwrap();
        let got = resolve(file.to_str().unwrap(), None, None).unwrap();
        assert_eq!(got, file.canonicalize().unwrap());
    }

    #[test]
    fn resolve_relative_to_current_dir() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "x").unwrap();
        let got = resolve("a.txt", Some(dir.path()), None).unwrap();
        assert_eq!(got, dir.path().join("a.txt").canonicalize().unwrap());
    }

    #[test]
    fn resolve_falls_back_to_workspace() {
        let cur = tempfile::tempdir().unwrap();
        let ws = tempfile::tempdir().unwrap();
        fs::write(ws.path().join("a.txt"), "x").unwrap();
        // Not present under cur, found under workspace.
        let got = resolve("a.txt", Some(cur.path()), Some(ws.path())).unwrap();
        assert_eq!(got, ws.path().join("a.txt").canonicalize().unwrap());
    }

    #[test]
    fn resolve_missing_is_none() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(resolve("nope.txt", Some(dir.path()), None), None);
    }

    #[test]
    fn cursor_anywhere_in_a_markdown_link_yields_its_target() {
        let text = "a [`Wind`](src/sim.rs#Wind) and [other](b.md)";
        for character in [2, 5, 15, 26] {
            assert_eq!(
                link_target_at(text, pos(0, character)).as_deref(),
                Some("src/sim.rs#Wind")
            );
        }
        assert_eq!(link_target_at(text, pos(0, 29)), None);
        assert_eq!(link_target_at(text, pos(0, 34)).as_deref(), Some("b.md"));
    }

    #[test]
    fn declaration_skips_uses_comments_and_longer_names() {
        let source =
            "// struct Wind\nuse a::Wind;\nstruct WindField;\n    pub(crate) struct Wind {\n";
        assert_eq!(declaration_of(source, "Wind"), Some(pos(3, 22)));
        assert_eq!(declaration_of(source, "Gone"), None);
    }

    fn jump(text: &str, character: u32) -> Option<Position> {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("sim.rs"), "\npub struct Wind;\n").unwrap();
        let doc = dir.path().join("model.md");
        fs::write(&doc, text).unwrap();
        Backend::new()
            .definition_at(&Url::from_file_path(doc).unwrap(), pos(0, character))
            .map(|location| location.range.start)
    }

    #[test]
    fn symbol_link_jumps_to_the_declaration() {
        assert_eq!(jump("[Wind](sim.rs#Wind)", 2), Some(pos(1, 11)));
    }

    #[test]
    fn unknown_symbol_opens_the_top_of_the_file() {
        assert_eq!(jump("[Gone](sim.rs#Gone)", 2), Some(pos(0, 0)));
    }

    #[test]
    fn heading_marker_is_not_a_path() {
        assert_eq!(jump("# Wind", 0), None);
    }
}
