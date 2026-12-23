//! The maps of one directory, each in a directory of its own: how each stands to its code,
//! and where a new one goes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use crate::diff::{self, Access, Diff, NOTES, Subject};
use crate::drift;
use crate::job::{self, Job};
use crate::map::{self, INDEX, Map};
use crate::record::Record;
use crate::session;
use crate::tasks::{self, Tasks};

const COMPARE: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub name: String,
    pub record: Option<Record>,
    /// Read without the code when `record` names no directory that exists.
    pub map: Map,
    pub behind: BTreeMap<String, Vec<String>>,
    /// The commits made since the index page was checked, when that can be told.
    pub age: Option<usize>,
    pub is_open: bool,
    pub job: Option<Job>,
    /// What the map is pointed at, by name.
    pub branches: Vec<Branch>,
}

/// One diff of a map.
#[derive(Debug, Clone)]
pub struct Branch {
    pub location: PathBuf,
    /// The error says why it cannot be read.
    pub diff: Result<Diff, String>,
    /// The state of the task it belongs to, when that is known.
    pub task: Option<tasks::State>,
    pub is_open: bool,
    pub job: Option<Job>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Broken,
    Running,
    /// The worktree is not on this machine.
    Gone,
    NotFetched,
    Merged,
    Closed,
    /// The branch is the same as main.
    Same,
    /// The last run ended without writing what it was for.
    Stopped,
    Unwritten,
    /// The branch changed since the notes were written.
    MovedOn,
    /// With the number of notes.
    Noted(usize),
}

impl Branch {
    pub fn standing(&self) -> Standing {
        let Ok(diff) = &self.diff else {
            return Standing::Broken;
        };
        if self.job.as_ref().is_some_and(|job| job.running) {
            return Standing::Running;
        }
        if let Subject::Pr { state, .. } = &diff.pointer.subject {
            match state.as_str() {
                "MERGED" => return Standing::Merged,
                "CLOSED" => return Standing::Closed,
                _ => {}
            }
        }
        match diff.access {
            Access::Gone => return Standing::Gone,
            Access::NotFetched => return Standing::NotFetched,
            Access::Here => {}
        }
        if diff.files.is_empty() {
            Standing::Same
        } else if self.job.is_some() {
            Standing::Stopped
        } else if !diff.pages.contains_key(NOTES) {
            Standing::Unwritten
        } else if !diff.behind().is_empty() {
            Standing::MovedOn
        } else {
            Standing::Noted(diff.notes.notes.len())
        }
    }

    pub fn label(&self) -> String {
        match &self.diff {
            Ok(diff) => diff.pointer.label.clone(),
            Err(_) => {
                let name = self.location.file_name();
                name.map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Running,
    /// It is not recorded which directory the map describes.
    Unknown,
    /// The recorded directory is not on this machine.
    Gone,
    /// The last run ended without doing what it was for.
    Stopped,
    Empty,
    Behind,
    Current,
}

impl Entry {
    pub fn state(&self) -> State {
        let Some(record) = &self.record else {
            return State::Unknown;
        };
        if self.job.as_ref().is_some_and(|job| job.running) {
            State::Running
        } else if !record.dir.is_dir() {
            State::Gone
        } else if self.job.is_some() {
            State::Stopped
        } else if !self.map.pages.contains_key(INDEX) {
            State::Empty
        } else if !self.behind.is_empty() {
            State::Behind
        } else {
            State::Current
        }
    }
}

type Files = Vec<(PathBuf, Option<SystemTime>, u64)>;
type Stamp = (Option<Record>, Option<String>, Files);

/// Reads the maps of a directory again and again, and only what changed since the last
/// time.
#[derive(Debug)]
pub struct Catalog {
    root: PathBuf,
    branches: BTreeMap<PathBuf, (Files, Instant, Result<Diff, String>)>,
    known: BTreeMap<PathBuf, (Stamp, Entry)>,
}

impl Catalog {
    pub fn new(root: PathBuf) -> Self {
        Catalog {
            root,
            branches: BTreeMap::new(),
            known: BTreeMap::new(),
        }
    }

    /// Every map there is now, by name. A directory with neither a page nor a record is not
    /// one. A finished run is cleared once what it was for is done.
    pub fn scan(&mut self) -> Result<Vec<Entry>, String> {
        let open = session::open_maps();
        let tasks = Tasks::of_user();
        let mut branches = std::mem::take(&mut self.branches);
        let mut known = std::mem::take(&mut self.known);
        let mut found = Vec::new();
        for (name, location) in directories(&self.root)? {
            let record = Record::read(&location);
            let head = record.as_ref().and_then(|r| drift::head(&r.dir));
            let files = files_of(&location);
            let is_page = |path: &PathBuf| path.extension().is_some_and(|e| e == "md");
            if record.is_none() && !files.iter().any(|(path, ..)| is_page(path)) {
                continue;
            }
            let stamp = (record, head, files);
            let mut entry = match known.remove(&location) {
                Some((old, entry)) if old == stamp => entry,
                _ => read(name, &location, stamp.0.clone())?,
            };
            entry.is_open = open.contains(&location);
            entry.job = Job::read(&location);
            if let Some(job) = &entry.job
                && !job.running
                && !job.is_unfinished(&entry.map.pages, &entry.behind)
            {
                job::clear(&location);
                entry.job = None;
            }
            entry.branches = Vec::new();
            for at in diff::locations(&location).into_values() {
                let now = files_of(&at);
                let known = branches
                    .remove(&at)
                    .filter(|(old, read, _)| *old == now && read.elapsed() < COMPARE);
                let (_, read, diff) = known.unwrap_or_else(|| {
                    let diff = Diff::load(&entry.map.dir, &at, &entry.map.pages);
                    (Files::new(), Instant::now(), diff)
                });
                let branch = branch(at.clone(), diff.clone(), &open, &tasks);
                self.branches.insert(at, (now, read, diff));
                entry.branches.push(branch);
            }
            self.known.insert(location, (stamp, entry.clone()));
            found.push(entry);
        }
        Ok(found)
    }
}

fn read(name: String, location: &Path, record: Option<Record>) -> Result<Entry, String> {
    let map = match &record {
        Some(record) if record.dir.is_dir() => Map::load(&record.dir, location)?,
        _ => Map {
            location: location.to_path_buf(),
            pages: map::pages(location)?,
            ..Map::default()
        },
    };
    let has_code = map.dir.is_dir();
    let age = map.head.as_deref().and_then(|head| {
        let commit = map.pages.get(INDEX)?.commit.as_deref()?;
        drift::commits_since(&map.dir, commit, head)
    });
    Ok(Entry {
        name,
        record,
        behind: if has_code {
            map.behind()
        } else {
            BTreeMap::new()
        },
        age,
        map,
        is_open: false,
        job: None,
        branches: Vec::new(),
    })
}

fn branch(
    location: PathBuf,
    diff: Result<Diff, String>,
    open: &BTreeSet<PathBuf>,
    tasks: &Tasks,
) -> Branch {
    let mut job = Job::read(&location);
    if let (Some(last), Ok(diff)) = (&job, &diff)
        && !last.running
        && !last.is_unfinished(&diff.pages, &diff.behind())
    {
        job::clear(&location);
        job = None;
    }
    let task = diff.as_ref().ok().and_then(|d| match &d.pointer.subject {
        Subject::Checkout(root) => tasks.of_checkout(root),
        Subject::Pr { .. } => None,
    });
    Branch {
        is_open: open.contains(&location),
        location,
        diff,
        task,
        job,
    }
}

fn files_of(location: &Path) -> Files {
    let mut files: Vec<_> = std::fs::read_dir(location)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            Some((entry.path(), meta.modified().ok(), meta.len()))
        })
        .collect();
    files.sort();
    files
}

/// The directories directly in `root` by name, hidden ones left out.
pub fn directories(root: &Path) -> Result<BTreeMap<String, PathBuf>, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", root.display());
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(root).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        if let Some(name) = path.file_name().and_then(|n| n.to_str())
            && !name.starts_with('.')
            && path.is_dir()
        {
            found.insert(name.to_string(), path.clone());
        }
    }
    Ok(found)
}

/// Makes an empty map in `root` for what `record` names, called like that directory, with a
/// number behind the name when it is taken. Returns its location.
pub fn create(root: &Path, record: &Record) -> Result<PathBuf, String> {
    let base = record
        .dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("{} has no name to call a map by", record.dir.display()))?;
    let taken: BTreeSet<String> = directories(root)?.into_keys().collect();
    let name = std::iter::once(base.to_string())
        .chain((2..).map(|n| format!("{base}-{n}")))
        .find(|name| !taken.contains(name))
        .unwrap_or_default();
    let location = root.join(name);
    std::fs::create_dir(&location).map_err(|e| format!("{}: {e}", location.display()))?;
    record.write(&location)?;
    Ok(location)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Account;

    #[test]
    fn maps_are_told_from_other_directories_and_a_new_one_never_takes_a_name() {
        let root = std::env::temp_dir().join(format!("hmap-catalog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["maps/city", "maps/other", "maps/.git", "code/city"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        let maps = root.join("maps");
        std::fs::write(maps.join("city/index.md"), "[a](gone.rs)").unwrap();
        let mut catalog = Catalog::new(maps.clone());
        let states = |entries: Vec<Entry>| -> Vec<(String, State)> {
            entries
                .into_iter()
                .map(|e| (e.name.clone(), e.state()))
                .collect()
        };
        let city = "city".to_string();
        assert_eq!(
            states(catalog.scan().unwrap()),
            [(city.clone(), State::Unknown)]
        );

        let record = Record {
            dir: root.join("code/city"),
            account: Account::Hobby,
        };
        assert_eq!(create(&maps, &record).unwrap(), maps.join("city-2"));
        record.write(&maps.join("city")).unwrap();
        assert_eq!(
            states(catalog.scan().unwrap()),
            [(city, State::Behind), ("city-2".to_string(), State::Empty)]
        );
        std::fs::remove_dir_all(root.join("code")).unwrap();
        assert_eq!(catalog.scan().unwrap()[0].state(), State::Gone);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
