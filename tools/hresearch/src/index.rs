//! The index over every project's research files: a SQLite file in the cache, derived
//! from the notes tree and brought up to date whenever it is opened, so it never has to
//! be rebuilt by hand and deleting it is always safe.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, UNIX_EPOCH};

use regex::Regex;
use rusqlite::{Connection, Transaction, params, params_from_iter, types::Value};

use crate::Error;
use crate::card;
use crate::layout::{EXT, Layout};
use crate::lock::{self, Versions};
use crate::marks;

/// The `PRAGMA user_version` naming the table layout. An index of any other version is
/// rebuilt on open.
pub const SCHEMA_VERSION: i64 = 5;

pub const UNPINNED: &str = "unpinned";

const TABLES: [&str; 7] = ["cards", "crates", "tags", "urls", "idents", "links", "docs"];
const TRIGRAM: usize = 3;
const CARD_FILES: [&str; 5] = [
    "question.txt",
    "card.json",
    "sources.json",
    "retracted.json",
    "tags.json",
];

static VERSION: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^v?(\d+(?:\.\d+)*(?:[-+][\w.]+)?)$").ok());
static DOCS_RS: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^https?://docs\.rs/([^/#?]+)(?:/([^/#?]+))?").ok());
static DOCS_ITEM: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\b(struct|enum|trait|fn|type|macro|derive|constant|attr|union)\.(\w+)\.html").ok()
});
static CAMEL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\b([A-Z][a-z0-9]+[A-Z]\w*)\b|\b([A-Z][a-z]+\w*)::").ok());

/// One research file, as the index lists it.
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
    /// The crate most of the card's sources name.
    pub krate: Option<String>,
    /// That crate's most-cited pinned version, or [`UNPINNED`].
    pub version: Option<String>,
}

impl Card {
    /// `<project>/<topic>/<task>/<stem>`, what a link to this card names.
    pub fn target(&self) -> String {
        let stem = Path::new(&self.dir)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        format!("{}/{stem}", self.location())
    }

    /// `<project>/<topic>/<task>`, the task the card was researched in.
    pub fn location(&self) -> String {
        format!("{}/{}/{}", self.project, self.topic, self.task)
    }
}

/// Empty fields select everything. A card has to hold every word of `terms`, in its own
/// text or in the text of a source it cites; a word of three letters or more matches
/// anywhere inside a word, a shorter one only at the start of a word of the card's own
/// text. `from` and `to` are inclusive bounds on a card's `YYYY-MM-DD` date; `krate` is
/// `<name>` or `<name>@<version>`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub terms: String,
    pub tags: Vec<String>,
    pub shape: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub krate: Option<String>,
    pub project: Option<String>,
    /// Only cards linking to this target, `<project>/<topic>/<task>/<stem>` for a card.
    pub links_to: Option<String>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind {
    File,
    Struct,
    Enum,
    Interface,
    Function,
    Constant,
    Package,
}

/// An editor symbol for a card: its question, an identifier it cites, or its crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    pub path: PathBuf,
    /// The zero-based line of the card the identifier is first named on; 0 for the
    /// question and the crate.
    pub line: u32,
    /// `<project>/<task> [<crate>@<version>] [<tag>]`.
    pub container: String,
}

/// A card pinning a crate below the newest version a lock holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stale {
    pub card: Card,
    pub krate: String,
    pub pinned: String,
    pub locked: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MatchedIn {
    WordStartsOfCard,
    Card,
    Sources,
}

#[derive(Debug, Clone, Copy)]
struct Rank {
    matched_in: MatchedIn,
    bm25: f64,
}

impl Rank {
    const UNSEARCHED: Self = Self {
        matched_in: MatchedIn::WordStartsOfCard,
        bm25: 0.0,
    };

    fn best_first(&self, other: &Self) -> Ordering {
        self.matched_in
            .cmp(&other.matched_in)
            .then(self.bm25.total_cmp(&other.bm25))
    }
}

struct Row {
    card: Card,
    idents: String,
    urls: String,
    rank: Rank,
}

pub struct Index {
    conn: Connection,
    layout: Layout,
}

impl Index {
    /// Opens the index, creating it or rebuilding it when its schema differs from
    /// [`SCHEMA_VERSION`], then brings it up to date with the notes tree.
    pub fn open(layout: &Layout) -> Result<Self, Error> {
        let path = layout.index_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut conn = Connection::open(&path)?;
        conn.busy_timeout(Duration::from_secs(30))?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version != SCHEMA_VERSION {
            create_schema(&mut conn)?;
        }
        let mut index = Self {
            conn,
            layout: layout.clone(),
        };
        index.refresh()?;
        Ok(index)
    }

    fn refresh(&mut self) -> Result<(), Error> {
        let notes = self.layout.notes();
        let tx = self.conn.transaction()?;
        let stored: HashMap<String, f64> = {
            let mut stmt = tx.prepare("SELECT dir, mtime FROM cards")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut seen = BTreeSet::new();
        for (dir, rendered) in card_dirs(&notes) {
            let key = dir.display().to_string();
            let mtime = card_mtime(&dir, &rendered);
            if stored.get(&key) != Some(&mtime) {
                index_card(&tx, &notes, &dir, &rendered, mtime)?;
            }
            seen.insert(key);
        }
        for key in stored.keys().filter(|k| !seen.contains(*k)) {
            delete_card(&tx, key)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The unretracted cards the filter selects, newest first. With terms, the cards
    /// matching in their own text come before those matching only through a source, each
    /// by search rank.
    pub fn cards(&self, filter: &Filter) -> Result<Vec<Card>, Error> {
        Ok(self.rows(filter)?.into_iter().map(|r| r.card).collect())
    }

    fn rows(&self, filter: &Filter) -> Result<Vec<Row>, Error> {
        let mut wheres = vec!["c.retracted IS NULL".to_string()];
        let mut params: Vec<Value> = Vec::new();
        let words = search_words(&filter.terms);
        let ranks = if words.is_empty() {
            None
        } else {
            Some(self.ranks(&words)?)
        };
        for tag in &filter.tags {
            wheres.push("EXISTS (SELECT 1 FROM tags g WHERE g.dir = c.dir AND g.tag = ?)".into());
            params.push(Value::Text(tag.clone()));
        }
        if let Some(target) = &filter.links_to {
            wheres
                .push("EXISTS (SELECT 1 FROM links l WHERE l.dir = c.dir AND l.target = ?)".into());
            params.push(Value::Text(target.clone()));
        }
        let mut eq = |column: &str, value: &Option<String>, op: &str| {
            if let Some(v) = value {
                wheres.push(format!("c.{column} {op} ?"));
                params.push(Value::Text(v.clone()));
            }
        };
        eq("shape", &filter.shape, "=");
        eq("project", &filter.project, "=");
        eq("date", &filter.from, ">=");
        eq("date", &filter.to, "<=");
        if let Some(spec) = &filter.krate {
            let (name, ver) = spec.split_once('@').unwrap_or((spec, ""));
            params.push(Value::Text(norm_crate(name)));
            if ver.is_empty() {
                wheres.push(
                    "EXISTS (SELECT 1 FROM crates k WHERE k.dir = c.dir AND k.crate = ?)".into(),
                );
            } else {
                wheres.push("EXISTS (SELECT 1 FROM crates k WHERE k.dir = c.dir AND k.crate = ? AND k.version = ?)".into());
                params.push(Value::Text(ver.to_string()));
            }
        }
        let sql = format!(
            "SELECT c.dir, c.path, c.project, c.topic, c.task, c.date, c.shape, c.question, \
             c.primary_crate, c.primary_version, \
             (SELECT group_concat(tag, ' ') FROM (SELECT tag FROM tags g WHERE g.dir = c.dir ORDER BY tag)), \
             docs.idents, docs.urls, docs.rowid \
             FROM docs JOIN cards c ON c.dir = docs.dir WHERE {} \
             ORDER BY c.date DESC, c.stem DESC",
            wheres.join(" AND ")
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let selected = stmt.query_map(params_from_iter(params), |r| {
            let id: i64 = r.get(13)?;
            let rank = match &ranks {
                Some(ranks) => ranks.get(&id).copied(),
                None => Some(Rank::UNSEARCHED),
            };
            let Some(rank) = rank else {
                return Ok(None);
            };
            Ok(Some(Row {
                card: card_from_row(r)?,
                idents: r.get(11)?,
                urls: r.get(12)?,
                rank,
            }))
        })?;
        let mut rows: Vec<Row> = selected
            .filter_map(Result::transpose)
            .collect::<rusqlite::Result<_>>()?;
        rows.sort_by(|a, b| a.rank.best_first(&b.rank));
        Ok(rows)
    }

    fn ranks(&self, words: &[String]) -> Result<HashMap<i64, Rank>, Error> {
        let (long, short): (Vec<&String>, Vec<&String>) =
            words.iter().partition(|w| w.chars().count() >= TRIGRAM);
        let mut ranks = HashMap::new();
        if !long.is_empty() {
            let anywhere = all_of(&long, "");
            let in_card = format!("card : ({anywhere})");
            for (query, matched_in) in
                [(&anywhere, MatchedIn::Sources), (&in_card, MatchedIn::Card)]
            {
                for (id, bm25) in self.matches("fulltext", query)? {
                    ranks.insert(id, Rank { matched_in, bm25 });
                }
            }
            if !short.is_empty() {
                let with_short = self.matches("docs", &all_of(&short, "*"))?;
                ranks.retain(|id, _| with_short.contains_key(id));
            }
        }
        let every: Vec<&String> = words.iter().collect();
        for (id, bm25) in self.matches("docs", &all_of(&every, "*"))? {
            let matched_in = MatchedIn::WordStartsOfCard;
            ranks.insert(id, Rank { matched_in, bm25 });
        }
        Ok(ranks)
    }

    fn matches(&self, table: &str, query: &str) -> Result<HashMap<i64, f64>, Error> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT rowid, bm25({table}) FROM {table} WHERE {table} MATCH ?1"
        ))?;
        let rows = stmt.query_map(params![query], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every tag on an unretracted card with its card count, most used first.
    pub fn tags(&self) -> Result<Vec<(String, usize)>, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT g.tag, COUNT(*) FROM tags g JOIN cards c ON c.dir = g.dir \
             WHERE c.retracted IS NULL GROUP BY g.tag ORDER BY COUNT(*) DESC, g.tag",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, usize>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The unretracted cards that link to `card`, newest first.
    pub fn linked_from(&self, card: &Card) -> Result<Vec<Card>, Error> {
        self.cards(&Filter {
            links_to: Some(card.target()),
            ..Filter::default()
        })
    }

    /// The unretracted cards sharing a cited source, a tag, a crate or the task with
    /// `card`, most closely related first.
    pub fn related(&self, card: &Card) -> Result<Vec<Related>, Error> {
        let others: Vec<Card> = self
            .cards(&Filter::default())?
            .into_iter()
            .filter(|c| c.dir != card.dir)
            .collect();
        let sources = self.column_per_dir("urls", "url")?;
        let crates = self.column_per_dir("crates", "crate")?;
        let mine_sources = sources.get(&card.dir).cloned().unwrap_or_default();
        let mine_crates = crates.get(&card.dir).cloned().unwrap_or_default();
        let mut related: Vec<Related> = others
            .into_iter()
            .map(|other| {
                let shared_sources = sources
                    .get(&other.dir)
                    .map_or(0, |s| s.intersection(&mine_sources).count());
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
    ) -> Result<HashMap<String, BTreeSet<String>>, Error> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT dir, {column} FROM {table}"))?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out: HashMap<String, BTreeSet<String>> = HashMap::new();
        for row in rows {
            let (dir, value) = row?;
            out.entry(dir).or_default().insert(value);
        }
        Ok(out)
    }

    /// The symbols `space S` lists for `query`, ranked for a session working in `cwd`:
    /// best match first, then cards current with the worktree's `Cargo.lock`, then
    /// cards from the worktree's project. Every word of the query must occur in a
    /// symbol's name.
    pub fn symbols(&self, query: &str, cwd: &Path) -> Result<Vec<Symbol>, Error> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let rows = self.rows(&Filter {
            terms: query.to_string(),
            ..Filter::default()
        })?;
        let lock = lock::find(&self.layout, cwd).and_then(|l| lock::versions(&l));
        let this_project = self
            .layout
            .worktree_root(cwd)
            .and_then(|r| self.layout.project_of(&r));
        let mut ranked = Vec::new();
        for r in rows {
            let tag = lock::version_tag(
                r.card.krate.as_deref(),
                r.card.version.as_deref(),
                lock.as_ref(),
            );
            let mut container = format!("{}/{}", r.card.project, r.card.task);
            let package = r.card.krate.as_ref().map(|k| {
                let p = format!("{k}@{}", r.card.version.as_deref().unwrap_or(UNPINNED));
                if tag == "-" { p } else { format!("{p} {tag}") }
            });
            if let Some(p) = &package {
                container = format!("{container} {p}");
            } else if tag != "-" {
                container = format!("{container} {tag}");
            }
            let mut candidates = vec![(r.card.question.clone(), SymbolKind::File, None)];
            if !words.is_empty() {
                let kinds = symbol_kinds(&r.urls);
                for ident in r.idents.split_whitespace() {
                    let kind = kinds.get(ident).copied().unwrap_or(SymbolKind::Constant);
                    candidates.push((ident.to_string(), kind, Some(ident.to_string())));
                }
                if let Some(p) = package {
                    candidates.push((p, SymbolKind::Package, None));
                }
            }
            let mut lines: Option<Vec<String>> = None;
            for (name, kind, ident) in candidates {
                let lower = name.to_lowercase();
                if !words.iter().all(|w| lower.contains(w.as_str())) {
                    continue;
                }
                let line = match ident {
                    Some(ident) => {
                        let lines = lines.get_or_insert_with(|| {
                            std::fs::read_to_string(&r.card.path)
                                .map(|t| t.lines().map(String::from).collect())
                                .unwrap_or_default()
                        });
                        ident_line(lines, &ident)
                    }
                    None => 0,
                };
                let key = (
                    r.rank,
                    tag != "current",
                    r.card.project.as_str() != this_project.as_deref().unwrap_or("\0"),
                );
                ranked.push((
                    key,
                    Symbol {
                        name,
                        kind,
                        path: r.card.path.clone(),
                        line,
                        container: container.clone(),
                    },
                ));
            }
        }
        ranked
            .sort_by(|(a, _), (b, _)| a.0.best_first(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        Ok(ranked.into_iter().take(200).map(|(_, s)| s).collect())
    }

    /// Every unretracted card pinning a crate below the newest version `lock` holds of
    /// it, newest card first.
    pub fn stale(&self, lock: &Versions) -> Result<Vec<Stale>, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT c.dir, k.crate, k.version FROM crates k JOIN cards c ON c.dir = k.dir \
             WHERE c.retracted IS NULL AND k.version != ?1 ORDER BY c.date DESC, c.stem DESC, k.crate",
        )?;
        let pins = stmt
            .query_map(params![UNPINNED], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let cards: HashMap<String, Card> = self
            .cards(&Filter::default())?
            .into_iter()
            .map(|c| (c.dir.clone(), c))
            .collect();
        let mut out = Vec::new();
        for (dir, krate, pinned) in pins {
            let (Some(card), Some(locked)) = (cards.get(&dir), lock.get(&krate)) else {
                continue;
            };
            let Some(pinned_key) = lock::version_key(&pinned) else {
                continue;
            };
            let newest = locked
                .iter()
                .filter_map(|v| Some((lock::version_key(v)?, v)))
                .max();
            if let Some((newest_key, newest)) = newest
                && pinned_key < newest_key
            {
                out.push(Stale {
                    card: card.clone(),
                    krate,
                    pinned,
                    locked: newest.clone(),
                });
            }
        }
        Ok(out)
    }
}

fn create_schema(conn: &mut Connection) -> Result<(), Error> {
    let tx = conn.transaction()?;
    for table in TABLES {
        tx.execute(&format!("DROP TABLE IF EXISTS {table}"), [])?;
    }
    tx.execute("DROP TABLE IF EXISTS fulltext", [])?;
    tx.execute(
        "CREATE TABLE cards (dir TEXT PRIMARY KEY, mtime REAL, project TEXT, topic TEXT, task TEXT, \
         stem TEXT, date TEXT, shape TEXT, question TEXT, path TEXT, primary_crate TEXT, \
         primary_version TEXT, retracted TEXT)",
        [],
    )?;
    tx.execute(
        "CREATE TABLE crates (dir TEXT, crate TEXT, version TEXT)",
        [],
    )?;
    tx.execute("CREATE INDEX crates_dir ON crates(dir)", [])?;
    for (table, col) in [
        ("tags", "tag"),
        ("urls", "url"),
        ("idents", "ident"),
        ("links", "target"),
    ] {
        tx.execute(&format!("CREATE TABLE {table} (dir TEXT, {col} TEXT)"), [])?;
        tx.execute(&format!("CREATE INDEX {table}_dir ON {table}(dir)"), [])?;
        tx.execute(&format!("CREATE INDEX {table}_{col} ON {table}({col})"), [])?;
    }
    tx.execute(
        "CREATE VIRTUAL TABLE docs USING fts5(dir UNINDEXED, question, body, idents, urls, tags, \
         tokenize=\"unicode61 tokenchars '_'\")",
        [],
    )?;
    tx.execute(
        "CREATE VIRTUAL TABLE fulltext USING fts5(card, sources, content='', \
         contentless_delete=1, tokenize='trigram')",
        [],
    )?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}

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

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    out.sort();
    out
}

fn card_dirs(notes: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    for project in subdirs(notes) {
        for topic in subdirs(&project) {
            for task in subdirs(&topic) {
                let research = task.join("research");
                for dir in subdirs(&research.join("sources")) {
                    let name = dir
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let rendered = research.join(format!("{name}.{EXT}"));
                    if rendered.is_file() && dir.join("card.json").is_file() {
                        out.push((dir, rendered));
                    }
                }
            }
        }
    }
    out
}

fn card_mtime(dir: &Path, rendered: &Path) -> f64 {
    CARD_FILES
        .iter()
        .map(|f| dir.join(f))
        .chain(std::iter::once(rendered.to_path_buf()))
        .filter_map(|p| {
            p.metadata()
                .ok()?
                .modified()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()
        })
        .map(|d| d.as_secs_f64())
        .fold(0.0, f64::max)
}

fn read_json(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn delete_card(tx: &Transaction<'_>, key: &str) -> Result<(), Error> {
    tx.execute(
        "DELETE FROM fulltext WHERE rowid IN (SELECT rowid FROM docs WHERE dir = ?1)",
        params![key],
    )?;
    for table in TABLES {
        tx.execute(&format!("DELETE FROM {table} WHERE dir = ?1"), params![key])?;
    }
    Ok(())
}

fn index_card(
    tx: &Transaction<'_>,
    notes: &Path,
    dir: &Path,
    rendered: &Path,
    mtime: f64,
) -> Result<(), Error> {
    let key = dir.display().to_string();
    let rel: Vec<String> = dir
        .strip_prefix(notes)
        .map(|r| {
            r.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    let [project, topic, task, ..] = rel.as_slice() else {
        return Ok(());
    };
    let card = read_json(&dir.join("card.json"))
        .filter(serde_json::Value::is_object)
        .unwrap_or_default();
    let sources = read_json(&dir.join("sources.json"))
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let urls: Vec<String> = sources
        .iter()
        .filter_map(|s| s.get("url")?.as_str().map(String::from))
        .collect();
    let retracted = read_json(&dir.join("retracted.json"))
        .and_then(|r| r.get("reason")?.as_str().map(String::from));
    let question = std::fs::read_to_string(dir.join("question.txt"))
        .map(|q| q.trim().to_string())
        .unwrap_or_default();
    let tags = marks::read_tags(dir);
    let mut strings = Vec::new();
    card_strings(&card, &mut strings);
    let body = strings.join("\n");
    let pairs: Vec<(String, String)> = urls.iter().filter_map(|u| crate_of(u)).collect();
    let (krate, version) = primary_crate(&pairs).unzip();
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let date: String = name.chars().take(10).collect();
    let shape = card
        .get("shape")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("card")
        .to_string();
    delete_card(tx, &key)?;
    tx.execute(
        "INSERT INTO cards VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
        params![
            key,
            mtime,
            project,
            topic,
            task,
            name,
            date,
            shape,
            question,
            rendered.display().to_string(),
            krate,
            version,
            retracted
        ],
    )?;
    let unique_pairs: BTreeSet<&(String, String)> = pairs.iter().collect();
    for (n, v) in unique_pairs {
        tx.execute("INSERT INTO crates VALUES (?1,?2,?3)", params![key, n, v])?;
    }
    let idents = card_idents(&urls, &body);
    for t in &tags {
        tx.execute("INSERT INTO tags VALUES (?1,?2)", params![key, t])?;
    }
    for u in urls.iter().collect::<BTreeSet<_>>() {
        tx.execute("INSERT INTO urls VALUES (?1,?2)", params![key, u])?;
    }
    for i in &idents {
        tx.execute("INSERT INTO idents VALUES (?1,?2)", params![key, i])?;
    }
    for target in card::json_links(&card) {
        tx.execute("INSERT INTO links VALUES (?1,?2)", params![key, target])?;
    }
    let (idents, urls, tags) = (idents.join(" "), urls.join(" "), tags.join(" "));
    tx.execute(
        "INSERT INTO docs VALUES (?1,?2,?3,?4,?5,?6)",
        params![key, question, body, idents, urls, tags],
    )?;
    let card_text = [question, body, idents, urls, tags].join("\n");
    tx.execute(
        "INSERT INTO fulltext (rowid, card, sources) VALUES (?1,?2,?3)",
        params![
            tx.last_insert_rowid(),
            card_text,
            source_texts(dir, &sources)
        ],
    )?;
    Ok(())
}

fn source_texts(dir: &Path, sources: &[serde_json::Value]) -> String {
    sources
        .iter()
        .filter_map(|s| s.get("id")?.as_i64())
        .filter_map(|id| std::fs::read(dir.join(format!("{id}.txt"))).ok())
        .filter(|bytes| !bytes.contains(&0))
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

fn card_strings(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::String(s) => out.push(s.clone()),
        serde_json::Value::Array(list) => list.iter().for_each(|v| card_strings(v, out)),
        serde_json::Value::Object(map) => map
            .iter()
            .filter(|(k, _)| k.as_str() != "shape")
            .for_each(|(_, v)| card_strings(v, out)),
        _ => {}
    }
}

fn card_idents(urls: &[String], text: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut add = |name: &str| {
        if !seen.iter().any(|s| s == name) {
            seen.push(name.to_string());
        }
    };
    if let Some(re) = DOCS_ITEM.as_ref() {
        for url in urls {
            for c in re.captures_iter(url) {
                if let Some(m) = c.get(2) {
                    add(m.as_str());
                }
            }
        }
    }
    if let Some(re) = CAMEL.as_ref() {
        for c in re.captures_iter(text) {
            if let Some(m) = c.get(1).or_else(|| c.get(2)) {
                add(m.as_str());
            }
        }
    }
    seen
}

fn symbol_kinds(urls: &str) -> HashMap<String, SymbolKind> {
    let mut kinds = HashMap::new();
    let Some(re) = DOCS_ITEM.as_ref() else {
        return kinds;
    };
    for c in re.captures_iter(urls) {
        let (Some(item), Some(name)) = (c.get(1), c.get(2)) else {
            continue;
        };
        let kind = match item.as_str() {
            "struct" | "union" | "type" => SymbolKind::Struct,
            "enum" => SymbolKind::Enum,
            "trait" => SymbolKind::Interface,
            "constant" => SymbolKind::Constant,
            _ => SymbolKind::Function,
        };
        kinds.entry(name.as_str().to_string()).or_insert(kind);
    }
    kinds
}

fn ident_line(lines: &[String], ident: &str) -> u32 {
    let Ok(re) = Regex::new(&format!(r"\b{}\b", regex::escape(ident))) else {
        return 0;
    };
    lines
        .iter()
        .position(|l| re.is_match(l))
        .and_then(|i| u32::try_from(i).ok())
        .unwrap_or(0)
}

fn search_words(terms: &str) -> Vec<String> {
    terms
        .split_whitespace()
        .map(|w| w.replace('"', ""))
        .filter(|w| !w.is_empty())
        .collect()
}

fn all_of(words: &[&String], suffix: &str) -> String {
    words
        .iter()
        .map(|w| format!("\"{w}\"{suffix}"))
        .collect::<Vec<_>>()
        .join(" AND ")
}

/// A crate name compared the way Cargo does: `-` and `_` alike, case folded.
pub fn norm_crate(name: &str) -> String {
    name.replace('-', "_").to_lowercase()
}

fn norm_version(r: &str) -> String {
    VERSION
        .as_ref()
        .and_then(|re| re.captures(r))
        .and_then(|c| c.get(1))
        .map_or_else(|| UNPINNED.to_string(), |m| m.as_str().to_string())
}

/// The `(crate, version)` a URL names: docs.rs by its path, a GitHub `blob` by its
/// repository (or `crates/<name>/`) and ref; any other host names none.
pub fn crate_of(url: &str) -> Option<(String, String)> {
    if let Some(c) = DOCS_RS.as_ref().and_then(|re| re.captures(url)) {
        let mut name = c.get(1)?.as_str().to_string();
        let mut ver = c.get(2).map(|m| m.as_str().to_string());
        if name == "crate" {
            let rest = url.split_once("docs.rs/crate/")?.1;
            let mut parts = rest.split('/');
            name = parts.next().unwrap_or_default().to_string();
            ver = parts.next().map(String::from);
        }
        if name.is_empty() {
            return None;
        }
        let version = match ver.as_deref() {
            None | Some("latest" | "*") => UNPINNED.to_string(),
            Some(v) => norm_version(v),
        };
        return Some((norm_crate(&name), version));
    }
    let (_, repo, r, path) = crate::store::github_blob(url)?;
    let segments: Vec<&str> = path.split('/').collect();
    let name = match segments.as_slice() {
        ["crates", name, _, ..] => (*name).to_string(),
        _ => repo,
    };
    Some((norm_crate(&name), norm_version(&r)))
}

fn primary_crate(pairs: &[(String, String)]) -> Option<(String, String)> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for (n, _) in pairs {
        *counts.entry(n).or_default() += 1;
    }
    let best = counts.values().copied().max()?;
    let name = pairs
        .iter()
        .map(|(n, _)| n)
        .find(|n| counts.get(n.as_str()) == Some(&best))?;
    let pinned: Vec<&String> = pairs
        .iter()
        .filter(|(n, v)| n == name && v != UNPINNED)
        .map(|(_, v)| v)
        .collect();
    let mut tally: HashMap<&str, usize> = HashMap::new();
    for v in &pinned {
        *tally.entry(v).or_default() += 1;
    }
    let version = match tally.values().copied().max() {
        None => UNPINNED.to_string(),
        Some(top) => pinned
            .iter()
            .find(|v| tally.get(v.as_str()) == Some(&top))
            .map_or_else(|| UNPINNED.to_string(), |v| (*v).clone()),
    };
    Some((name.clone(), version))
}
