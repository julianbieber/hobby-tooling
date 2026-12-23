//! Agent runs without a terminal: one process per map that writes or refreshes its pages,
//! may change nothing but the map, and goes on when the program that started it ends.

use std::collections::BTreeMap;
use std::fs::File;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::diff::NOTES;
use crate::expand;
use crate::map::{INDEX, Map};
use crate::page::Page;
use crate::session::{self, Account};

/// The last run on a map or on a diff, running or ended. Each has runs of its own, told
/// apart by its location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub running: bool,
    /// Whether it is for the first page rather than for a refresh.
    pub first_page: bool,
    pub started: SystemTime,
    asked: BTreeMap<String, Option<String>>,
}

impl Job {
    /// The last run on the map at `location` that was not cleared.
    pub fn read(location: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(file(location, "json")).ok()?;
        let value: Value = serde_json::from_str(&text).ok()?;
        let asked = value.get("asked")?.as_object()?;
        let pid = value.get("pid")?.as_u64()?;
        Some(Job {
            running: runs(pid, location),
            first_page: value.get("first_page")?.as_bool()?,
            started: UNIX_EPOCH + Duration::from_secs(value.get("started")?.as_u64()?),
            asked: asked
                .iter()
                .map(|(name, commit)| (name.clone(), commit.as_str().map(str::to_string)))
                .collect(),
        })
    }

    /// Whether a page this run was for is still missing, or still behind at the commit it
    /// had when the run started.
    pub fn is_unfinished(
        &self,
        pages: &BTreeMap<String, Page>,
        behind: &BTreeMap<String, Vec<String>>,
    ) -> bool {
        self.asked
            .iter()
            .any(|(name, commit)| match pages.get(name) {
                None => true,
                Some(page) => behind.contains_key(name) && page.commit == *commit,
            })
    }
}

/// Forgets the last run on the map at `location` and what it printed.
pub fn clear(location: &Path) {
    for kind in ["json", "log"] {
        let _ = std::fs::remove_file(file(location, kind));
    }
}

/// What the last run on the map at `location` printed.
pub fn log(location: &Path) -> String {
    std::fs::read_to_string(file(location, "log")).unwrap_or_default()
}

/// Starts an agent that writes the first page of `map` when it has none, and otherwise
/// brings the pages in `behind` up to date. With a diff it writes the notes of that diff and
/// nothing on the map. Fails while an earlier run on the same goes on.
pub fn start(
    map: &Map,
    behind: &BTreeMap<String, Vec<String>>,
    account: Account,
) -> Result<Child, String> {
    let location = map.diff.as_ref().map_or(&map.location, |d| &d.location);
    if Job::read(location).is_some_and(|job| job.running) {
        return Err("the agent already works on this map".to_string());
    }
    let commit = |name: &String| map.page(name).and_then(|p| p.commit.clone());
    let first_page = match &map.diff {
        Some(diff) => !diff.pages.contains_key(NOTES),
        None => !map.pages.contains_key(INDEX),
    };
    let (prompt, asked) = if let Some(diff) = &map.diff {
        let mut asked: BTreeMap<_, _> = behind.keys().map(|n| (n.clone(), commit(n))).collect();
        asked.insert(NOTES.to_string(), commit(&NOTES.to_string()));
        (expand::notes(map, diff, behind), asked)
    } else if first_page {
        let asked = BTreeMap::from([(INDEX.to_string(), None)]);
        (expand::first_page(map), asked)
    } else {
        let asked = behind.keys().map(|n| (n.clone(), commit(n))).collect();
        (expand::refresh(map, behind), asked)
    };
    let json = file(location, "json");
    let log = file(location, "log");
    let failed = |e: std::io::Error| format!("{}: {e}", log.display());
    std::fs::create_dir_all(session::runtime()).map_err(failed)?;
    let out = File::create(&log).map_err(failed)?;
    let errors = out.try_clone().map_err(failed)?;
    let mut words = words(map, account, &prompt)?.into_iter();
    let program = words.next().unwrap_or_default();
    let child = Command::new(&program)
        .args(words)
        .current_dir(&map.dir)
        .env_remove("ZELLIJ")
        .env_remove("ZELLIJ_SESSION_NAME")
        .env_remove("ZELLIJ_PANE_ID")
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(errors)
        .process_group(0)
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let value = json!({
        "pid": child.id(),
        "first_page": first_page,
        "started": started.as_secs(),
        "asked": asked,
    });
    std::fs::write(&json, value.to_string()).map_err(|e| format!("{}: {e}", json.display()))?;
    Ok(child)
}

fn words(map: &Map, account: Account, prompt: &str) -> Result<Vec<String>, String> {
    let (guide, checker) = expand::standing(map)?;
    let location = map.diff.as_ref().map_or(&map.location, |d| &d.location);
    let location = location.display().to_string();
    let mut others = Vec::new();
    let mut repos = vec![map.dir.display().to_string()];
    if let Some(diff) = &map.diff {
        let code = diff.code.display().to_string();
        others = vec![map.location.display().to_string(), code.clone()];
        repos.push(code);
    }
    let mut words: Vec<String> = account.command().iter().map(|w| w.to_string()).collect();
    let mut add = |more: &[&str]| words.extend(more.iter().map(|w| w.to_string()));
    match account {
        Account::Hobby | Account::Work => {
            add(&["-p", prompt, "--append-system-prompt", &guide]);
            for dir in std::iter::once(&location).chain(&others) {
                add(&["--add-dir", dir]);
            }
            add(&["--permission-mode", "dontAsk"]);
            add(&["--restricted", "--strict-mcp-config"]);
            add(&["--no-session-persistence"]);
            add(&["--tools", "Read,Grep,Glob,Edit,Write,Bash"]);
            add(&["--allowedTools", "Read", "Grep", "Glob"]);
            add(&[&format!("Edit(/{location}/**)")]);
            add(&[&format!("Bash({checker})")]);
            for command in ["diff", "log", "show"] {
                add(&[&format!("Bash(git {command} *)")]);
                for repo in &repos {
                    add(&[&format!("Bash(git -C {repo} {command} *)")]);
                }
            }
            add(&["--disallowedTools", "Bash(git * --output*)"]);
        }
        Account::Vibe => {
            let whole = format!("{guide}\n\n{prompt}");
            add(&["-p", &whole]);
            for dir in std::iter::once(&location).chain(&others) {
                add(&["--add-dir", dir]);
            }
            add(&["--smart-approve"]);
        }
    }
    Ok(words)
}

fn file(location: &Path, kind: &str) -> PathBuf {
    let key: String = location
        .display()
        .to_string()
        .chars()
        .map(|c| if c == '/' { '%' } else { c })
        .collect();
    session::runtime().join(format!("{key}.job.{kind}"))
}

fn runs(pid: u64, location: &Path) -> bool {
    let command = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let location = location.display().to_string();
    command
        .split(|b| *b == 0)
        .any(|word| word == location.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::Page;

    fn job(asked: &[(&str, Option<&str>)]) -> Job {
        Job {
            running: false,
            first_page: false,
            started: UNIX_EPOCH,
            asked: asked
                .iter()
                .map(|(n, c)| ((*n).to_string(), c.map(str::to_string)))
                .collect(),
        }
    }

    #[test]
    fn a_run_is_finished_once_its_pages_moved_on_even_when_they_fell_behind_again() {
        let mut map = Map::default();
        let first = job(&[("index", None)]);
        assert!(first.is_unfinished(&map.pages, &BTreeMap::new()));
        let page = Page::parse("index", "---\ncommit: abc\n---\n");
        map.pages.insert("index".to_string(), page);
        let behind = BTreeMap::from([("index".to_string(), vec![String::new()])]);
        assert!(!first.is_unfinished(&map.pages, &behind));
        assert!(job(&[("index", Some("abc"))]).is_unfinished(&map.pages, &behind));
        assert!(!job(&[("index", Some("abc"))]).is_unfinished(&map.pages, &BTreeMap::new()));
        assert!(!job(&[("index", Some("old"))]).is_unfinished(&map.pages, &behind));
    }

    #[test]
    fn claude_may_edit_only_under_the_map() {
        let map = Map {
            dir: PathBuf::from("/code"),
            location: PathBuf::from("/maps/city"),
            ..Map::default()
        };
        let words = words(&map, Account::Hobby, "p").unwrap();
        let edits: Vec<&String> = words.iter().filter(|w| w.starts_with("Edit")).collect();
        assert_eq!(edits, ["Edit(//maps/city/**)"]);
        assert!(words.contains(&"dontAsk".to_string()));
    }

    #[test]
    fn only_a_process_that_was_given_the_map_counts_as_its_run() {
        let own = u64::from(std::process::id());
        assert!(!runs(own, Path::new("/no/such/map")));
        assert!(runs(
            own,
            &std::env::args().next().map(PathBuf::from).unwrap()
        ));
    }
}
