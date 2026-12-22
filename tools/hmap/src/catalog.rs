//! The maps of one directory, each in a directory of its own: how each stands to its code,
//! and where a new one goes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::drift;
use crate::job::{self, Job};
use crate::map::{self, INDEX, Map};
use crate::record::Record;
use crate::session;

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

type Stamp = (
    Option<Record>,
    Option<String>,
    Vec<(PathBuf, Option<SystemTime>, u64)>,
);

/// Reads the maps of a directory again and again, and only what changed since the last
/// time.
#[derive(Debug)]
pub struct Catalog {
    root: PathBuf,
    known: BTreeMap<PathBuf, (Stamp, Entry)>,
}

impl Catalog {
    pub fn new(root: PathBuf) -> Self {
        Catalog {
            root,
            known: BTreeMap::new(),
        }
    }

    /// Every map there is now, by name. A directory with neither a page nor a record is not
    /// one. A finished run is cleared once what it was for is done.
    pub fn scan(&mut self) -> Result<Vec<Entry>, String> {
        let open = session::open_maps();
        let mut known = std::mem::take(&mut self.known);
        let mut found = Vec::new();
        for (name, location) in directories(&self.root)? {
            let record = Record::read(&location);
            let head = record.as_ref().and_then(|r| drift::head(&r.dir));
            let files = files(&location);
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
                && !job.is_unfinished(&entry.map, &entry.behind)
            {
                job::clear(&location);
                entry.job = None;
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
    })
}

fn files(location: &Path) -> Vec<(PathBuf, Option<SystemTime>, u64)> {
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
