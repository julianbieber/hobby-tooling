//! Reading the research index `hresearch` derives from every project's cards. Only
//! `hresearch` writes the index or a card's tags; this module asks it to.

use std::path::{Path, PathBuf};
use std::process::Command;

use rusqlite::{Connection, OpenFlags, params_from_iter, types::Value};

/// The `PRAGMA user_version` of the index layout this module reads.
pub const SCHEMA_VERSION: i64 = 3;

pub const SHAPES: [&str; 3] = ["card", "matrix", "figure"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub dir: String,
    pub path: PathBuf,
    pub project: String,
    pub topic: String,
    pub task: String,
    pub date: String,
    pub shape: String,
    pub question: String,
    pub tags: Vec<String>,
    pub krate: Option<String>,
    pub version: Option<String>,
}

impl Card {
    /// `<project>/<topic>/<task>`, the task the card was researched in.
    pub fn location(&self) -> String {
        format!("{}/{}/{}", self.project, self.topic, self.task)
    }
}

/// Empty fields select everything. `from` and `to` are inclusive bounds compared as
/// strings against a card's `YYYY-MM-DD` date.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub terms: String,
    pub tags: Vec<String>,
    pub shape: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Related {
    pub card: Card,
    pub shared_sources: usize,
    pub shared_tags: Vec<String>,
    pub shared_crates: Vec<String>,
    pub same_task: bool,
}

impl Related {
    /// What the two cards share, as one line: `1 source · tag tilemap · same task · bevy`.
    pub fn reasons(&self) -> String {
        let mut out = Vec::new();
        if self.shared_sources > 0 {
            let s = if self.shared_sources == 1 { "" } else { "s" };
            out.push(format!("{} source{s}", self.shared_sources));
        }
        if !self.shared_tags.is_empty() {
            out.push(format!("tag {}", self.shared_tags.join(",")));
        }
        if self.same_task {
            out.push("same task".into());
        }
        if !self.shared_crates.is_empty() {
            out.push(self.shared_crates.join(","));
        }
        out.join(" · ")
    }

    fn rank(&self) -> usize {
        self.shared_sources * 4
            + self.shared_tags.len() * 3
            + usize::from(self.same_task) * 2
            + self.shared_crates.len()
    }
}

pub struct Index {
    conn: Connection,
}

/// Where `hresearch` keeps the index: `$XDG_CACHE_HOME/hresearch/index.sqlite`,
/// else `~/.cache/hresearch/index.sqlite`.
pub fn default_path() -> PathBuf {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".cache"));
    cache.join("hresearch").join("index.sqlite")
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// Brings the index up to date with the cards on disk by running
/// `hresearch refresh`. The error is the message to show; the index may then be stale.
pub fn refresh() -> Result<(), String> {
    let out = Command::new("hresearch")
        .arg("refresh")
        .output()
        .map_err(|e| format!("hresearch refresh: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "hresearch refresh: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// Adds or removes tags on a card through `hresearch tag`, the only writer of a card's
/// tags. Returns the card's tags after the change.
pub fn set_tags(card: &Card, tags: &[String], remove: bool) -> Result<Vec<String>, String> {
    let mut cmd = Command::new("hresearch");
    cmd.arg("tag");
    if remove {
        cmd.arg("--remove");
    }
    cmd.arg(&card.path).args(tags);
    let out = cmd.output().map_err(|e| format!("hresearch tag: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "hresearch tag: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .map(String::from)
        .collect())
}

fn fts_query(terms: &str) -> String {
    terms
        .split_whitespace()
        .map(|w| w.replace('"', ""))
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect::<Vec<_>>()
        .join(" AND ")
}

const CARD_COLUMNS: &str = "c.dir, c.path, c.project, c.topic, c.task, c.date, c.shape, \
     c.question, c.primary_crate, c.primary_version, \
     (SELECT group_concat(tag, ' ') FROM (SELECT tag FROM tags g WHERE g.dir = c.dir ORDER BY tag))";

fn card_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Card> {
    let tags: Option<String> = row.get(10)?;
    Ok(Card {
        dir: row.get(0)?,
        path: PathBuf::from(row.get::<_, String>(1)?),
        project: row.get(2)?,
        topic: row.get(3)?,
        task: row.get(4)?,
        date: row.get(5)?,
        shape: row.get(6)?,
        question: row.get(7)?,
        krate: row.get(8)?,
        version: row.get(9)?,
        tags: tags
            .map(|t| t.split_whitespace().map(String::from).collect())
            .unwrap_or_default(),
    })
}

impl Index {
    /// Opens the index read-only. Fails when the file is missing or was written by an
    /// `hresearch` whose schema differs from [`SCHEMA_VERSION`]; the message says which.
    pub fn open(path: &Path) -> Result<Self, String> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if version != SCHEMA_VERSION {
            return Err(format!(
                "index schema {version}, expected {SCHEMA_VERSION}: reinstall hlib or hresearch"
            ));
        }
        Ok(Self { conn })
    }

    /// The unretracted cards the filter selects: by search rank when it has terms,
    /// else newest first.
    pub fn cards(&self, filter: &Filter) -> Result<Vec<Card>, String> {
        let mut wheres = vec!["c.retracted IS NULL".to_string()];
        let mut params: Vec<Value> = Vec::new();
        let query = fts_query(&filter.terms);
        let (from, order) = if query.is_empty() {
            ("cards c", "c.date DESC, c.stem DESC")
        } else {
            wheres.push("docs MATCH ?".into());
            params.push(Value::Text(query));
            (
                "docs JOIN cards c ON c.dir = docs.dir",
                "bm25(docs), c.date DESC",
            )
        };
        for tag in &filter.tags {
            wheres.push("EXISTS (SELECT 1 FROM tags g WHERE g.dir = c.dir AND g.tag = ?)".into());
            params.push(Value::Text(tag.clone()));
        }
        if let Some(shape) = &filter.shape {
            wheres.push("c.shape = ?".into());
            params.push(Value::Text(shape.clone()));
        }
        if let Some(from) = &filter.from {
            wheres.push("c.date >= ?".into());
            params.push(Value::Text(from.clone()));
        }
        if let Some(to) = &filter.to {
            wheres.push("c.date <= ?".into());
            params.push(Value::Text(to.clone()));
        }
        let sql = format!(
            "SELECT {CARD_COLUMNS} FROM {from} WHERE {} ORDER BY {order}",
            wheres.join(" AND ")
        );
        self.collect(&sql, params)
    }

    /// Every tag on an unretracted card with its card count, most used first.
    pub fn tags(&self) -> Result<Vec<(String, usize)>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT g.tag, COUNT(*) FROM tags g JOIN cards c ON c.dir = g.dir \
                 WHERE c.retracted IS NULL GROUP BY g.tag ORDER BY COUNT(*) DESC, g.tag",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))
            .map_err(|e| e.to_string())?;
        rows.collect::<rusqlite::Result<_>>()
            .map_err(|e| e.to_string())
    }

    /// The unretracted cards sharing a cited source, a tag, a crate or the task with
    /// `card`, most closely related first.
    pub fn related(&self, card: &Card) -> Result<Vec<Related>, String> {
        let others = self.collect(
            &format!("SELECT {CARD_COLUMNS} FROM cards c WHERE c.retracted IS NULL AND c.dir != ?"),
            vec![Value::Text(card.dir.clone())],
        )?;
        let sources = self.column_per_dir("urls", "url")?;
        let crates = self.column_per_dir("crates", "crate")?;
        let mine_sources = sources.get(&card.dir).cloned().unwrap_or_default();
        let mine_crates = crates.get(&card.dir).cloned().unwrap_or_default();
        let mut related: Vec<Related> = others
            .into_iter()
            .map(|other| {
                let shared_sources = sources
                    .get(&other.dir)
                    .map(|s| s.intersection(&mine_sources).count())
                    .unwrap_or(0);
                let shared_tags = other
                    .tags
                    .iter()
                    .filter(|t| card.tags.contains(t))
                    .cloned()
                    .collect();
                let shared_crates = crates
                    .get(&other.dir)
                    .map(|s| s.intersection(&mine_crates).cloned().collect())
                    .unwrap_or_default();
                let same_task = other.location() == card.location();
                Related {
                    card: other,
                    shared_sources,
                    shared_tags,
                    shared_crates,
                    same_task,
                }
            })
            .filter(|r| r.rank() > 0)
            .collect();
        related.sort_by(|a, b| {
            b.rank()
                .cmp(&a.rank())
                .then_with(|| b.card.date.cmp(&a.card.date))
        });
        Ok(related)
    }

    fn column_per_dir(
        &self,
        table: &str,
        column: &str,
    ) -> Result<std::collections::HashMap<String, std::collections::BTreeSet<String>>, String> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT dir, {column} FROM {table}"))
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        let mut out: std::collections::HashMap<_, std::collections::BTreeSet<_>> =
            Default::default();
        for row in rows {
            let (dir, value) = row.map_err(|e| e.to_string())?;
            out.entry(dir).or_default().insert(value);
        }
        Ok(out)
    }

    fn collect(&self, sql: &str, params: Vec<Value>) -> Result<Vec<Card>, String> {
        let mut stmt = self.conn.prepare(sql).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params_from_iter(params), card_from_row)
            .map_err(|e| e.to_string())?;
        rows.collect::<rusqlite::Result<_>>()
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests;
