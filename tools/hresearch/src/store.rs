//! Fetching a source as text, and the store shared by every task that keeps a
//! version-pinned source so it is fetched once.

use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use sha2::{Digest, Sha256};

use crate::{Error, Layout};

static GITHUB_BLOB: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^https://github\.com/([^/]+)/([^/]+)/blob/([^/]+)/([^#]+)").ok());
static DOCS_RS_PINNED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^https://docs\.rs/(?:crate/)?[^/]+/\d+\.\d+\.\d+(?:[-+][\w.]+)?(?:/|$)").ok()
});
static TAG_REF: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^v?\d+\.\d+\.\d+(?:[-+][\w.]+)?$").ok());

const BLOCK_TAGS: [&str; 17] = [
    "p", "div", "li", "br", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "pre", "section", "article",
    "dt", "dd", "table",
];

/// `(owner, repo, ref, path)` of a GitHub `blob` URL.
pub fn github_blob(url: &str) -> Option<(String, String, String, String)> {
    let caps = GITHUB_BLOB.as_ref()?.captures(url)?;
    let get = |i| caps.get(i).map(|m| m.as_str().to_string());
    Some((get(1)?, get(2)?, get(3)?, get(4)?))
}

/// A URL names a fixed version: a full `x.y.z` on docs.rs, or a version-shaped tag on a
/// GitHub `blob`.
pub fn is_pinned(url: &str) -> bool {
    if DOCS_RS_PINNED.as_ref().is_some_and(|re| re.is_match(url)) {
        return true;
    }
    github_blob(url).is_some_and(|(_, _, r, _)| TAG_REF.as_ref().is_some_and(|re| re.is_match(&r)))
}

/// The pinned-source store, one file per URL under `<cache>/hresearch/sources`.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(layout: &Layout) -> Self {
        Self {
            dir: layout.cache().join("sources"),
        }
    }

    fn path(&self, url: &str) -> PathBuf {
        let key = url.split('#').next().unwrap_or(url);
        let hex: String = Sha256::digest(key.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        self.dir.join(format!("{hex}.txt"))
    }

    /// The stored text of a pinned URL; `None` for an unpinned one or one never stored.
    pub fn get(&self, url: &str) -> Option<String> {
        if !is_pinned(url) {
            return None;
        }
        std::fs::read_to_string(self.path(url)).ok()
    }

    /// Stores the text of a pinned URL; an unpinned one is ignored.
    pub fn put(&self, url: &str, text: &str) -> Result<(), Error> {
        if !is_pinned(url) {
            return Ok(());
        }
        let path = self.path(url);
        std::fs::create_dir_all(&self.dir)?;
        let tmp = path.with_extension(format!("txt.{}.tmp", std::process::id()));
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }
}

/// The text of a source: an HTML page reduced to its text, anything else as fetched. A
/// GitHub `blob` URL is fetched raw, and a `file://` URL is read from disk.
pub fn fetch_text(url: &str) -> Result<String, Error> {
    let (content_type, body) = fetch_raw(url)?;
    if content_type.to_lowercase().contains("html") || body.trim_start().starts_with('<') {
        Ok(extract_text(&body))
    } else {
        Ok(body)
    }
}

fn fetch_url(url: &str) -> String {
    match github_blob(url) {
        Some((owner, repo, r, path)) => {
            format!("https://raw.githubusercontent.com/{owner}/{repo}/{r}/{path}")
        }
        None => url.to_string(),
    }
}

fn fetch_raw(url: &str) -> Result<(String, String), Error> {
    if let Some(path) = url.strip_prefix("file://") {
        let bytes = std::fs::read(path)?;
        return Ok((String::new(), String::from_utf8_lossy(&bytes).into_owned()));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let mut resp = agent
        .get(&fetch_url(url))
        .header("User-Agent", "hresearch")
        .call()
        .map_err(|e| Error::Failed(e.to_string()))?;
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| Error::Failed(e.to_string()))?;
    Ok((content_type, String::from_utf8_lossy(&bytes).into_owned()))
}

/// The text of an HTML page: tags dropped, `script` and `style` content dropped, a line
/// break at every block tag, character references decoded.
pub fn extract_text(markup: &str) -> String {
    let mut out = String::new();
    let mut rest = markup;
    while let Some(open) = rest.find('<') {
        let (data, tail) = rest.split_at(open);
        out.push_str(&unescape(data));
        rest = tail;
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after
                .find("-->")
                .and_then(|i| after.get(i + 3..))
                .unwrap_or("");
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            rest = rest.find('>').and_then(|i| rest.get(i + 1..)).unwrap_or("");
            continue;
        }
        let closing = rest.starts_with("</");
        let name_start = if closing { 2 } else { 1 };
        let after_lt = rest.get(name_start..).unwrap_or("");
        let name: String = after_lt
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == ':')
            .collect::<String>()
            .to_ascii_lowercase();
        if name.is_empty() || !after_lt.starts_with(|c: char| c.is_ascii_alphabetic()) {
            out.push('<');
            rest = rest.get(1..).unwrap_or("");
            continue;
        }
        let Some(end) = tag_end(after_lt) else {
            break;
        };
        let self_closing = after_lt
            .get(..end)
            .is_some_and(|t| t.trim_end().ends_with('/'));
        rest = after_lt.get(end + 1..).unwrap_or("");
        if BLOCK_TAGS.contains(&name.as_str()) {
            out.push('\n');
        }
        if !closing && !self_closing && (name == "script" || name == "style") {
            rest = skip_raw_text(rest, &name);
        }
    }
    out.push_str(&unescape(rest));
    out
}

fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in tag.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (None, '>') => return Some(i),
            _ => {}
        }
    }
    None
}

fn skip_raw_text<'a>(rest: &'a str, name: &str) -> &'a str {
    let lower = rest.to_ascii_lowercase();
    let close = format!("</{name}");
    match lower.find(&close) {
        Some(i) => {
            let after = rest.get(i..).unwrap_or("");
            after
                .find('>')
                .and_then(|j| after.get(j + 1..))
                .unwrap_or("")
        }
        None => "",
    }
}

const ENTITIES: [(&str, &str); 24] = [
    ("amp", "&"),
    ("lt", "<"),
    ("gt", ">"),
    ("quot", "\""),
    ("apos", "'"),
    ("nbsp", "\u{a0}"),
    ("ndash", "–"),
    ("mdash", "—"),
    ("hellip", "…"),
    ("lsquo", "‘"),
    ("rsquo", "’"),
    ("ldquo", "“"),
    ("rdquo", "”"),
    ("laquo", "«"),
    ("raquo", "»"),
    ("copy", "©"),
    ("reg", "®"),
    ("trade", "™"),
    ("rarr", "→"),
    ("larr", "←"),
    ("times", "×"),
    ("middot", "·"),
    ("bull", "•"),
    ("zwj", "\u{200d}"),
];

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        let (head, tail) = rest.split_at(amp);
        out.push_str(head);
        match decode_ref(tail) {
            Some((text, used)) => {
                out.push_str(&text);
                rest = tail.get(used..).unwrap_or("");
            }
            None => {
                out.push('&');
                rest = tail.get(1..).unwrap_or("");
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_ref(s: &str) -> Option<(String, usize)> {
    let body = s.get(1..)?;
    let end = body.find(';').filter(|&i| i <= 32)?;
    let name = body.get(..end)?;
    let used = end + 2;
    if let Some(num) = name.strip_prefix('#') {
        let code = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse().ok()?,
        };
        return Some((char::from_u32(code)?.to_string(), used));
    }
    ENTITIES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, v)| (v.to_string(), used))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_and_style_text_is_dropped() {
        let html = "<p>keep</p><script>if (a < b) { x() }</script><style>p{}</style>tail";
        assert_eq!(extract_text(html), "\nkeep\ntail");
    }

    #[test]
    fn references_are_decoded_and_block_tags_break_lines() {
        assert_eq!(extract_text("a&amp;b<br/>c&#x41;&lt;"), "a&b\ncA<");
    }

    #[test]
    fn a_bare_angle_is_text() {
        assert_eq!(extract_text("1 < 2"), "1 < 2");
    }

    #[test]
    fn only_versioned_urls_are_pinned() {
        assert!(is_pinned("https://docs.rs/bevy/0.19.1/bevy/index.html"));
        assert!(is_pinned("https://github.com/o/r/blob/v1.2.3/src/x.rs"));
        assert!(!is_pinned("https://docs.rs/bevy/latest/bevy/index.html"));
        assert!(!is_pinned("https://docs.rs/bevy/0.19/bevy/index.html"));
        assert!(!is_pinned("https://github.com/o/r/blob/main/src/x.rs"));
    }
}
