//! What a map is read against: the difference one branch makes to the main version of the
//! mapped directory, with the notes written on it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::drift::{self, Change, git};
use crate::map::declared;
use crate::notes::{Mark, Notes};
use crate::page::{Block, Page, Target, plain};
use crate::record::{from_shown, shown};

/// The page of a diff that holds its notes.
pub const NOTES: &str = "notes";
/// What the name of every other page of a diff starts with; no page of a map starts so.
pub const OWN: char = '+';

const FILE: &str = "diff.json";
const DIFFS: &str = "diffs";

/// The version of the code that is compared with main.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// The root of a worktree, as it is on disk.
    Checkout(PathBuf),
    /// A pull request at the commit it was last fetched at.
    Pr {
        number: u64,
        head: String,
        /// `OPEN`, `MERGED` or `CLOSED`, as GitHub last said.
        state: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pointer {
    pub label: String,
    pub subject: Subject,
}

impl Pointer {
    pub fn read(location: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(location.join(FILE)).ok()?;
        let value: Value = serde_json::from_str(&text).ok()?;
        let field = |name: &str| value.get(name).and_then(Value::as_str).map(str::to_string);
        let subject = match value.get("pr").and_then(Value::as_u64) {
            Some(number) => Subject::Pr {
                number,
                head: field("head")?,
                state: field("state")?,
            },
            None => Subject::Checkout(from_shown(&field("checkout")?)),
        };
        Some(Pointer {
            label: field("label")?,
            subject,
        })
    }

    pub fn write(&self, location: &Path) -> Result<(), String> {
        let value = match &self.subject {
            Subject::Checkout(root) => json!({ "label": self.label, "checkout": shown(root) }),
            Subject::Pr {
                number,
                head,
                state,
            } => json!({ "label": self.label, "pr": number, "head": head, "state": state }),
        };
        let file = location.join(FILE);
        std::fs::write(&file, format!("{value:#}\n"))
            .map_err(|e| format!("{}: {e}", file.display()))
    }

    fn is_same_as(&self, other: &Pointer) -> bool {
        match (&self.subject, &other.subject) {
            (Subject::Pr { number: a, .. }, Subject::Pr { number: b, .. }) => a == b,
            (a, b) => a == b,
        }
    }
}

/// Whether the compared code can be read on this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Access {
    #[default]
    Here,
    /// The worktree does not exist.
    Gone,
    /// The commit of the pull request is not on this machine; `fetch` gets it.
    NotFetched,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// Relative to the mapped directory.
    pub path: String,
    pub change: Change,
    pub added: usize,
    pub removed: usize,
    old: Vec<(usize, usize)>,
}

#[derive(Debug, Clone)]
pub struct Diff {
    pub location: PathBuf,
    pub pointer: Pointer,
    pub access: Access,
    /// The changed counterpart of the mapped directory.
    pub code: PathBuf,
    /// The last commit the branch shares with main.
    pub base: String,
    pub commits: usize,
    /// Changes whenever the difference does. Pages of the diff record it as their commit.
    pub digest: String,
    pub files: Vec<File>,
    /// Every page of the diff by name, the notes among them.
    pub pages: BTreeMap<String, Page>,
    pub notes: Notes,
    marks: BTreeMap<(String, String), Mark>,
}

/// The directories of the diffs on the map at `location`, by name.
pub fn locations(location: &Path) -> BTreeMap<String, PathBuf> {
    let found = crate::catalog::directories(&location.join(DIFFS)).unwrap_or_default();
    let is_diff = |path: &PathBuf| path.join(FILE).is_file();
    found.into_iter().filter(|(_, p)| is_diff(p)).collect()
}

/// Where the diff called `name` on the map at `location` is.
pub fn location_of(location: &Path, name: &str) -> PathBuf {
    location.join(DIFFS).join(name)
}

/// Points the map at `location` at something and returns the directory of that diff, which
/// is the one already there when the map was pointed at the same before.
pub fn create(location: &Path, pointer: &Pointer) -> Result<PathBuf, String> {
    let known = locations(location);
    for at in known.values() {
        if Pointer::read(at).is_some_and(|p| p.is_same_as(pointer)) {
            return Ok(at.clone());
        }
    }
    let base = match &pointer.subject {
        Subject::Pr { number, .. } => format!("pr-{number}"),
        Subject::Checkout(_) => file_name(&pointer.label),
    };
    let at = std::iter::once(base.clone())
        .chain((2..).map(|n| format!("{base}-{n}")))
        .map(|name| location_of(location, &name))
        .find(|at| !at.exists())
        .unwrap_or_default();
    std::fs::create_dir_all(&at).map_err(|e| format!("{}: {e}", at.display()))?;
    pointer.write(&at)?;
    Ok(at)
}

/// Deletes the diff at `location` with its notes and pages, and the code fetched for it.
pub fn remove(dir: &Path, location: &Path) -> Result<(), String> {
    let is_diff = location.join(FILE).is_file()
        && location.parent().and_then(Path::file_name) == Some(DIFFS.as_ref());
    if !is_diff {
        return Err(format!("{} is not a diff", location.display()));
    }
    if let Some(Subject::Pr { number, head, .. }) = Pointer::read(location).map(|p| p.subject) {
        let _ = std::fs::remove_dir_all(export(dir, number, &head));
        let _ = git(dir, &["update-ref", "-d", &reference(number)]);
    }
    std::fs::remove_dir_all(location).map_err(|e| format!("{}: {e}", location.display()))
}

fn file_name(text: &str) -> String {
    let safe = |c: char| {
        if c.is_alphanumeric() || "-_@".contains(c) {
            c
        } else {
            '-'
        }
    };
    let name: String = text.chars().map(safe).collect();
    match name.trim_matches('-') {
        "" => "diff".to_string(),
        name => name.to_string(),
    }
}

/// A short text that is the same for the same `parts` on every machine.
pub fn fingerprint(parts: &[&[u8]]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.iter().chain(&[0]) {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{hash:016x}")
}

fn reference(number: u64) -> String {
    format!("refs/hmap/pr-{number}")
}

fn counterpart(root: &Path, prefix: &str) -> PathBuf {
    root.join(prefix).components().collect()
}

fn export(dir: &Path, number: u64, head: &str) -> PathBuf {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    let repo = fingerprint(&[dir.as_os_str().as_encoded_bytes()]);
    let head: String = head.chars().take(12).collect();
    cache
        .join("hmap")
        .join(format!("{repo}-pr-{number}-{head}"))
}

fn gh(dir: &Path, args: &[&str]) -> Result<Value, String> {
    let out = Command::new("gh")
        .args(args)
        .current_dir(dir)
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("gh: {e}"))?;
    if !out.status.success() {
        let errors = String::from_utf8_lossy(&out.stderr);
        return Err(format!("gh: {}", errors.lines().next().unwrap_or_default()));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("gh: {e}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pr {
    pub number: u64,
    pub title: String,
    pub branch: String,
    pub head: String,
    pub state: String,
    url: String,
}

const PR_FIELDS: &str = "number,title,headRefName,headRefOid,state,url";

impl Pr {
    fn from(value: &Value) -> Option<Self> {
        let field = |name: &str| value.get(name)?.as_str().map(str::to_string);
        Some(Pr {
            number: value.get("number")?.as_u64()?,
            title: field("title")?,
            branch: field("headRefName")?,
            head: field("headRefOid")?,
            state: field("state")?,
            url: field("url")?,
        })
    }

    pub fn pointer(&self) -> Pointer {
        Pointer {
            label: format!("#{} {}", self.number, self.title),
            subject: Subject::Pr {
                number: self.number,
                head: self.head.clone(),
                state: self.state.clone(),
            },
        }
    }
}

/// The open pull requests of the repository of `dir`.
pub fn open_prs(dir: &Path) -> Result<Vec<Pr>, String> {
    let args = ["pr", "list", "--limit", "100", "--json", PR_FIELDS];
    let listed = gh(dir, &args)?;
    Ok(listed
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Pr::from)
        .collect())
}

pub fn pr(dir: &Path, number: u64) -> Result<Pr, String> {
    let value = gh(
        dir,
        &["pr", "view", &number.to_string(), "--json", PR_FIELDS],
    )?;
    Pr::from(&value).ok_or_else(|| format!("gh says nothing about #{number}"))
}

/// Asks GitHub how the pull request of the diff at `location` stands and gets its code when
/// that is not here. Does nothing for a worktree.
pub fn fetch(dir: &Path, location: &Path) -> Result<(), String> {
    let Some(pointer) = Pointer::read(location) else {
        return Err(format!("{} cannot be read", location.join(FILE).display()));
    };
    let Subject::Pr { number, head, .. } = &pointer.subject else {
        return Ok(());
    };
    let now = pr(dir, *number)?;
    let to = export(dir, *number, &now.head);
    if !to.is_dir() {
        download(dir, &now, &to)?;
    }
    let next = now.pointer();
    if next != pointer {
        next.write(location)?;
    }
    if now.head != *head {
        let _ = std::fs::remove_dir_all(export(dir, *number, head));
    }
    Ok(())
}

fn download(dir: &Path, pr: &Pr, to: &Path) -> Result<(), String> {
    let repository = pr.url.split("/pull/").next().unwrap_or_default();
    let name = repository.trim_start_matches("https://");
    let slug = name.split_once('/').map_or(name, |(_, slug)| slug);
    let remotes = git(dir, &["remote", "-v"]).unwrap_or_default();
    let remote = remotes
        .lines()
        .find(|line| {
            let url = line.split_whitespace().nth(1).unwrap_or_default();
            url.trim_end_matches(".git").ends_with(slug)
        })
        .and_then(|line| line.split_whitespace().next())
        .unwrap_or(repository);
    let number = pr.number;
    let wanted = format!("+refs/pull/{number}/head:{}", reference(number));
    git(dir, &["fetch", "--quiet", "--no-tags", remote, &wanted])
        .ok_or_else(|| format!("#{number} could not be fetched from {remote}"))?;
    let failed = |e: std::io::Error| format!("{}: {e}", to.display());
    let partial = to.with_extension(format!("partial-{}", std::process::id()));
    std::fs::create_dir_all(&partial).map_err(failed)?;
    let top = git(dir, &["rev-parse", "--show-toplevel"]).unwrap_or_default();
    let mut archive = Command::new("git")
        .args(["-C", &top, "archive", "--format=tar", &pr.head])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(failed)?;
    let packed = archive.stdout.take().map_or_else(Stdio::null, Stdio::from);
    let unpacked = Command::new("tar")
        .args(["-x", "-C"])
        .arg(&partial)
        .stdin(packed)
        .stderr(Stdio::null())
        .status()
        .map_err(failed)?;
    let archived = archive.wait().map_err(failed)?;
    if !archived.success() || !unpacked.success() {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(format!("the code of #{number} could not be unpacked"));
    }
    std::fs::rename(&partial, to).map_err(failed)
}

/// The commit `head` shares with main, and how many commits it has since. Main is the
/// main branch of the remote or what is checked out in `dir`, whichever is nearer.
pub fn base(dir: &Path, head: &str) -> Option<(String, usize)> {
    const MAINS: [&str; 4] = [
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/main",
        "refs/remotes/origin/master",
        "HEAD",
    ];
    MAINS
        .into_iter()
        .filter_map(|main| {
            let base = git(dir, &["merge-base", main, head])?;
            let since = format!("{base}..{head}");
            let commits = git(dir, &["rev-list", "--count", &since])?.parse().ok()?;
            Some((base, commits))
        })
        .min_by_key(|(_, commits)| *commits)
}

struct Compared {
    root: PathBuf,
    prefix: String,
    base: String,
    head: Option<String>,
}

impl Compared {
    fn diff(&self, more: &[&str]) -> Option<String> {
        let relative = format!("--relative={}", self.prefix);
        let mut args = vec!["-c", "core.quotepath=off", "diff", "--no-ext-diff"];
        args.extend(["--no-color", "--no-renames", "--no-textconv"]);
        args.extend(["--src-prefix=a/", "--dst-prefix=b/"]);
        args.push(if self.prefix.is_empty() {
            "--no-relative"
        } else {
            &relative
        });
        args.extend(more);
        args.push(&self.base);
        args.extend(self.head.as_deref());
        args.push("--");
        git(&self.root, &args)
    }

    fn untracked(&self) -> Vec<String> {
        if self.head.is_some() {
            return Vec::new();
        }
        let code = self.root.join(&self.prefix);
        let args = ["ls-files", "--others", "--exclude-standard", "-z"];
        let listed = git(&code, &args).unwrap_or_default();
        let paths = listed.split('\0').filter(|p| !p.is_empty());
        paths.map(str::to_string).collect()
    }
}

impl Diff {
    /// Reads the diff at `location` on the map of `dir` that has the pages `mapped`.
    pub fn load(
        dir: &Path,
        location: &Path,
        mapped: &BTreeMap<String, Page>,
    ) -> Result<Self, String> {
        let pointer = Pointer::read(location)
            .ok_or_else(|| format!("{} cannot be read", location.join(FILE).display()))?;
        let pages = crate::map::pages(location)?;
        let notes = pages.get(NOTES).map(Notes::read).unwrap_or_default();
        let prefix = git(dir, &["rev-parse", "--show-prefix"])
            .ok_or_else(|| format!("{} is not in a git repository", dir.display()))?;
        let mut diff = Diff {
            location: location.to_path_buf(),
            pointer,
            access: Access::Here,
            code: PathBuf::new(),
            base: String::new(),
            commits: 0,
            digest: String::new(),
            files: Vec::new(),
            pages,
            notes,
            marks: BTreeMap::new(),
        };
        let (root, tip, head) = match &diff.pointer.subject {
            Subject::Checkout(root) => {
                let Some(tip) = drift::head(root) else {
                    diff.code = counterpart(root, &prefix);
                    diff.access = Access::Gone;
                    return Ok(diff);
                };
                (root.clone(), tip, None)
            }
            Subject::Pr { number, head, .. } => {
                let to = export(dir, *number, head);
                let known = git(dir, &["cat-file", "-e", &format!("{head}^{{commit}}")]);
                if !to.is_dir() || known.is_none() {
                    diff.code = counterpart(&to, &prefix);
                    diff.access = Access::NotFetched;
                    return Ok(diff);
                }
                diff.code = counterpart(&to, &prefix);
                (dir.to_path_buf(), head.clone(), Some(head.clone()))
            }
        };
        if head.is_none() {
            diff.code = counterpart(&root, &prefix);
        }
        let (base, commits) = base(dir, &tip)
            .ok_or_else(|| format!("{} shares no commit with main", diff.pointer.label))?;
        let compared = Compared {
            root,
            prefix,
            base,
            head,
        };
        diff.commits = commits;
        diff.read_files(&compared)?;
        diff.base = compared.base.clone();
        diff.marks = marks(dir, &compared, mapped, &diff.files);
        Ok(diff)
    }

    fn read_files(&mut self, compared: &Compared) -> Result<(), String> {
        let failed = || format!("git cannot compare {} with main", self.pointer.label);
        let listed = compared.diff(&["--name-status", "-z"]).ok_or_else(failed)?;
        let patch = compared.diff(&["--binary"]).ok_or_else(failed)?;
        let hunks = read_hunks(&compared.diff(&["--unified=0"]).ok_or_else(failed)?);
        let mut files: Vec<File> = drift::read_changes(&listed)
            .into_iter()
            .map(|(path, change)| {
                let hunks = hunks.get(&path).cloned().unwrap_or_default();
                File {
                    change,
                    added: hunks.iter().map(|h| h.added).sum(),
                    removed: hunks.iter().map(|h| h.removed).sum(),
                    old: hunks.iter().map(|h| h.old).collect(),
                    path,
                }
            })
            .collect();
        let mut parts = vec![compared.base.clone().into_bytes(), patch.into_bytes()];
        for path in compared.untracked() {
            let text = std::fs::read(self.code.join(&path)).unwrap_or_default();
            parts.push(path.clone().into_bytes());
            files.push(File {
                path,
                change: Change::Added,
                added: text.iter().filter(|b| **b == b'\n').count(),
                removed: 0,
                old: Vec::new(),
            });
            parts.push(text);
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        let parts: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
        self.digest = fingerprint(&parts);
        self.files = files;
        Ok(())
    }

    pub fn name(&self) -> &str {
        let name = self.location.file_name().and_then(|n| n.to_str());
        name.unwrap_or_default()
    }

    /// How `concept` of `page` is marked: by its note, or by the changes under its links as
    /// long as nothing was noted at all.
    pub fn mark(&self, page: &str, concept: &str) -> Option<Mark> {
        if self.pages.contains_key(NOTES) {
            return self.notes.on(page, concept).next().map(|n| n.mark);
        }
        let key = (page.to_string(), concept.to_string());
        self.marks.get(&key).copied()
    }

    /// The concepts of the map whose links lead to changed code, whatever was noted.
    pub fn touched(&self) -> impl Iterator<Item = (&str, &str, Mark)> {
        let marks = self.marks.iter();
        marks.map(|((page, concept), mark)| (page.as_str(), concept.as_str(), *mark))
    }

    /// Every page of the diff that is missing or was written for another state of the
    /// branch, with why.
    pub fn behind(&self) -> BTreeMap<String, Vec<String>> {
        let mut behind = BTreeMap::new();
        if self.access != Access::Here {
            return behind;
        }
        if !self.pages.contains_key(NOTES) && !self.files.is_empty() {
            let why = vec!["not written yet".to_string()];
            behind.insert(NOTES.to_string(), why);
        }
        for (name, page) in &self.pages {
            if page.commit.as_ref() != Some(&self.digest) {
                let why = vec!["the branch moved on".to_string()];
                behind.insert(name.clone(), why);
            }
        }
        behind
    }

    /// The changed files that `linked` paths name or contain.
    pub fn changed<'a>(&'a self, linked: &[String]) -> Vec<&'a File> {
        let is_linked = |file: &&File| {
            let mut linked = linked.iter();
            linked.any(|l| Path::new(&file.path).starts_with(l.trim_start_matches("./")))
        };
        self.files.iter().filter(is_linked).collect()
    }

    /// A shell command line that pages through the difference of `files`, or of everything
    /// when there are none, and the directory it runs in.
    pub fn viewer(&self, dir: &Path, files: &[&File]) -> (Vec<String>, PathBuf) {
        const SCRIPT: &str = r#"set -f; base=$1 head=$2; shift 2
{ git --no-pager diff --color=always --relative $base $head -- "$@"
  if [ -z "$head" ]; then
    git ls-files -z --others --exclude-standard -- "$@" |
      xargs -0 -r -n 1 git --no-pager diff --color=always --no-index -- /dev/null
  fi
} | less -R"#;
        let (at, head) = match &self.pointer.subject {
            Subject::Checkout(_) => (self.code.clone(), String::new()),
            Subject::Pr { head, .. } => (dir.to_path_buf(), head.clone()),
        };
        let words = ["sh", "-c", SCRIPT, "sh", &self.base, &head];
        let mut words: Vec<String> = words.map(str::to_string).to_vec();
        if files.is_empty() {
            words.push(".".to_string());
        }
        words.extend(files.iter().map(|f| f.path.clone()));
        (words, at)
    }

    /// The git command line that shows the difference; paths can follow it.
    pub fn command(&self, dir: &Path) -> String {
        match &self.pointer.subject {
            Subject::Checkout(_) => {
                let code = self.code.display();
                format!("git -C {code} diff --relative {} --", self.base)
            }
            Subject::Pr { head, .. } => {
                let dir = dir.display();
                format!("git -C {dir} diff --relative {} {head} --", self.base)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Hunk {
    old: (usize, usize),
    added: usize,
    removed: usize,
}

fn read_hunks(patch: &str) -> BTreeMap<String, Vec<Hunk>> {
    let mut found: BTreeMap<String, Vec<Hunk>> = BTreeMap::new();
    let mut path = String::new();
    let mut in_head = false;
    for line in patch.lines() {
        if line.starts_with("diff --git ") {
            in_head = true;
        } else if let Some(hunk) = line.strip_prefix("@@ -") {
            in_head = false;
            let mut sides = hunk.split(' ').map(|side| {
                let side = side.trim_start_matches('+');
                let (first, count) = side.split_once(',').unwrap_or((side, "1"));
                Some((first.parse::<usize>().ok()?, count.parse::<usize>().ok()?))
            });
            if let (Some(Some((first, removed))), Some(Some((_, added)))) =
                (sides.next(), sides.next())
            {
                let last = first + removed.max(1) - 1;
                found.entry(path.clone()).or_default().push(Hunk {
                    old: (first, last),
                    added,
                    removed,
                });
            }
        } else if in_head
            && let Some(name) = line
                .strip_prefix("--- a/")
                .or_else(|| line.strip_prefix("+++ b/"))
        {
            path = name.trim_end_matches('\t').to_string();
        }
    }
    found
}

/// The code links of `page` with the heading each stands under.
pub fn linked(page: &Page) -> Vec<(String, String, Option<String>)> {
    let mut found = Vec::new();
    let mut section = String::new();
    for block in &page.blocks {
        let spans: Vec<_> = match block {
            Block::Heading { spans, .. } => {
                section = plain(spans);
                spans.iter().collect()
            }
            Block::Text { spans, .. } => spans.iter().collect(),
            Block::Table(rows) => rows.iter().flatten().flatten().collect(),
            _ => Vec::new(),
        };
        for span in spans {
            if let Some(Target::Code { path, name }) = &span.link
                && !section.is_empty()
            {
                found.push((section.clone(), path.clone(), name.clone()));
            }
        }
    }
    found
}

fn marks(
    dir: &Path,
    compared: &Compared,
    mapped: &BTreeMap<String, Page>,
    files: &[File],
) -> BTreeMap<(String, String), Mark> {
    let mut sources: BTreeMap<&str, String> = BTreeMap::new();
    let mut marks = BTreeMap::new();
    for (page_name, page) in mapped.iter().filter(|(n, _)| !n.starts_with(OWN)) {
        for (concept, path, name) in linked(page) {
            let path = path.trim_start_matches("./");
            let under: Vec<&File> = files
                .iter()
                .filter(|f| Path::new(&f.path).starts_with(path))
                .collect();
            let Some(first) = under.first() else {
                continue;
            };
            let is_whole = first.path == path;
            let mark = if is_whole && first.change == Change::Removed {
                Mark::Removed
            } else {
                if let Some(name) = name.filter(|_| is_whole) {
                    let source = sources.entry(&first.path).or_insert_with(|| {
                        let at = format!("{}:{}{}", compared.base, compared.prefix, first.path);
                        git(dir, &["show", &at]).unwrap_or_default()
                    });
                    let extents = declared(source, &name);
                    let touches = |(from, to): &(usize, usize)| {
                        first.old.iter().any(|(a, b)| a <= to && b >= from)
                    };
                    if !extents.is_empty() && !extents.iter().any(touches) {
                        continue;
                    }
                }
                Mark::Changed
            };
            let key = (page_name.clone(), concept);
            let known = marks.entry(key).or_insert(mark);
            if *known != mark {
                *known = Mark::Changed;
            }
        }
    }
    marks
}

#[cfg(test)]
impl Diff {
    /// A diff in the state `now` that changes `src/a.rs`, and has `pages`.
    pub fn of_pages(location: &Path, label: &str, pages: &[(&str, &str)]) -> Self {
        let pages: BTreeMap<String, Page> = pages
            .iter()
            .map(|(n, s)| ((*n).to_string(), Page::parse(n, s)))
            .collect();
        Diff {
            location: location.to_path_buf(),
            pointer: Pointer {
                label: label.to_string(),
                subject: Subject::Checkout(PathBuf::from("/work").join(label)),
            },
            access: Access::Here,
            code: PathBuf::new(),
            base: String::new(),
            commits: 1,
            digest: "now".to_string(),
            files: vec![File {
                path: "src/a.rs".to_string(),
                change: Change::Edited,
                added: 1,
                removed: 1,
                old: vec![(1, 1)],
            }],
            notes: pages.get(NOTES).map(Notes::read).unwrap_or_default(),
            pages,
            marks: BTreeMap::new(),
        }
    }

    pub fn with_mark(mut self, page: &str, concept: &str, mark: Mark) -> Self {
        let key = (page.to_string(), concept.to_string());
        self.marks.insert(key, mark);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{Map, Side};

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("hmap-diff-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("main")).unwrap();
            let scratch = Scratch(root.canonicalize().unwrap());
            scratch.git("main", &["init", "-q", "-b", "main"]);
            scratch
        }

        fn git(&self, dir: &str, args: &[&str]) {
            let identity = ["-c", "user.name=t", "-c", "user.email=t@t"];
            let unsigned = [
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ];
            let args = [&identity[..], &unsigned[..], args].concat();
            assert!(git(&self.0.join(dir), &args).is_some(), "{args:?}");
        }

        fn write(&self, path: &str, text: &str) {
            let file = self.0.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }

        fn commit(&self, dir: &str) {
            self.git(dir, &["add", "-A"]);
            self.git(dir, &["commit", "-qm", "c"]);
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const INDEX: &str = "\
## Wind
[w](src/a.rs#wind)
## Rain
[r](src/a.rs#rain)
## Snow
[s](src/gone.rs)
## Sun
[s](src/sun.rs)
";

    fn scratch(name: &str) -> (Scratch, PathBuf, PathBuf) {
        let s = Scratch::new(name);
        s.write(
            "main/city/src/a.rs",
            "fn wind() {\n    1\n}\nfn rain() {\n    2\n}\n",
        );
        s.write("main/city/src/gone.rs", "fn snow() {}\n");
        s.write("main/city/src/sun.rs", "fn sun() {}\n");
        s.write("main/elsewhere.rs", "");
        s.commit("main");
        s.git("main", &["worktree", "add", "-q", "-b", "t@x", "../tree"]);
        s.write("map/index.md", INDEX);
        let pointer = Pointer {
            label: "t@x".to_string(),
            subject: Subject::Checkout(s.0.join("tree")),
        };
        let (dir, map) = (s.0.join("main/city"), s.0.join("map"));
        let at = create(&map, &pointer).unwrap();
        assert_eq!(create(&map, &pointer).unwrap(), at);
        assert_eq!(at, map.join("diffs/t@x"));
        assert_eq!(Pointer::read(&at), Some(pointer));
        (s, dir, at)
    }

    #[test]
    fn a_worktree_is_compared_as_it_is_on_disk_with_where_it_left_main() {
        let (s, dir, at) = scratch("disk");
        let load = || {
            Map::load_with(&dir, &s.0.join("map"), Some(&at))
                .unwrap()
                .diff
                .unwrap()
        };
        assert!(load().files.is_empty() && load().behind().is_empty());

        s.write(
            "tree/city/src/a.rs",
            "fn wind() {\n    1\n}\nfn rain() {\n    3\n}\n",
        );
        std::fs::remove_file(s.0.join("tree/city/src/gone.rs")).unwrap();
        s.commit("tree");
        s.write("tree/city/src/new.rs", "one\ntwo\n");
        s.write("tree/elsewhere.rs", "x");
        s.write("main/city/src/sun.rs", "fn sun() { later }\n");
        s.commit("main");
        let diff = load();
        let files: Vec<_> = diff
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.change, f.added, f.removed))
            .collect();
        let expected = [
            ("src/a.rs", Change::Edited, 1, 1),
            ("src/gone.rs", Change::Removed, 0, 1),
            ("src/new.rs", Change::Added, 2, 0),
        ];
        assert_eq!(files, expected);
        assert_eq!(diff.commits, 1);
        let touched: Vec<_> = diff.touched().map(|(_, c, m)| (c, m)).collect();
        assert_eq!(touched, [("Rain", Mark::Changed), ("Snow", Mark::Removed)]);

        s.write("tree/city/src/new.rs", "one\ntwo!\n");
        assert_ne!(load().digest, diff.digest);
    }

    #[test]
    fn a_checkout_behind_the_remote_does_not_put_landed_commits_into_the_difference() {
        let (s, dir, at) = scratch("remote");
        s.write("tree/city/src/landed.rs", "");
        s.commit("tree");
        s.git("tree", &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        s.write("tree/city/src/own.rs", "");
        s.commit("tree");
        let map = Map::load_with(&dir, &s.0.join("map"), Some(&at)).unwrap();
        let files = map.diff.unwrap().files;
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["src/own.rs"]);
    }

    #[test]
    fn links_in_notes_lead_into_the_branch_and_to_main_for_what_it_removed() {
        let (s, dir, at) = scratch("links");
        s.write("tree/city/src/new.rs", "fn hail() {}\n");
        std::fs::remove_file(s.0.join("tree/city/src/gone.rs")).unwrap();
        let load = || Map::load_with(&dir, &s.0.join("map"), Some(&at)).unwrap();
        let digest = load().diff.unwrap().digest;
        let notes = "## + Hail\n[h](src/new.rs#hail) [s](src/gone.rs#snow) [n](src/no.rs)\n\
                     ## ~ index.md#Fog\n";
        let file = "map/diffs/t@x/notes.md";
        s.write(file, &format!("---\ncommit: {digest}\n---\n{notes}"));
        let map = load();
        let side = |path, name| map.note_side(path, Some(name));
        assert_eq!(side("src/new.rs", "hail"), Side::Branch);
        assert_eq!(side("src/gone.rs", "snow"), Side::Main);
        let expected = [
            "notes.md:5: src/no.rs does not exist",
            "notes.md: index.md has no heading or box `Fog`",
        ];
        assert_eq!(map.check(), expected);
        assert_eq!(
            map.linked("index", "Hail"),
            ["src/new.rs", "src/gone.rs", "src/no.rs"]
        );
        assert!(remove(&dir, &s.0.join("map")).is_err());
        remove(&dir, &at).unwrap();
        assert!(!at.exists() && s.0.join("map/index.md").exists());
    }

    #[test]
    fn a_line_of_the_code_is_not_taken_for_the_name_of_a_file() {
        let patch = "diff --git a/x.md b/x.md\n--- a/x.md\n+++ b/x.md\n@@ -3,2 +3 @@ f\n\
                     --- a/y.md\n-z\n+q\n@@ -9,0 +9,4 @@\n+a\n";
        let hunks = read_hunks(patch);
        let read: Vec<_> = hunks["x.md"]
            .iter()
            .map(|h| (h.old, h.added, h.removed))
            .collect();
        assert_eq!(hunks.len(), 1);
        assert_eq!(read, [((3, 4), 1, 2), ((9, 9), 4, 0)]);
    }
}
