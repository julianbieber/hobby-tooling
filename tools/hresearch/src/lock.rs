//! The crate versions a worktree's `Cargo.lock` holds, and how a card's pinned version
//! compares to them.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::Layout;
use crate::index::{UNPINNED, norm_crate};

/// Every version a lock holds, per normalised crate name.
pub type Versions = HashMap<String, BTreeSet<String>>;

#[derive(Deserialize)]
struct LockFile {
    #[serde(default)]
    package: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: Option<String>,
    version: Option<String>,
}

/// The lock of the worktree `cwd` is in: the nearest `Cargo.lock` walking up from `cwd`
/// to the worktree root, or else the only one a level below the root.
pub fn find(layout: &Layout, cwd: &Path) -> Option<PathBuf> {
    let root = layout.worktree_root(cwd)?;
    let mut dir = cwd;
    loop {
        let lock = dir.join("Cargo.lock");
        if lock.is_file() {
            return Some(lock);
        }
        if dir == root {
            break;
        }
        dir = dir.parent()?;
    }
    let below: Vec<PathBuf> = std::fs::read_dir(&root)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path().join("Cargo.lock"))
        .filter(|p| p.is_file())
        .collect();
    match below.as_slice() {
        [only] => Some(only.clone()),
        _ => None,
    }
}

/// `None` when the file cannot be read or is not a lock.
pub fn versions(lock: &Path) -> Option<Versions> {
    let parsed: LockFile = toml::from_str(&std::fs::read_to_string(lock).ok()?).ok()?;
    let mut out = Versions::new();
    for p in parsed.package {
        if let (Some(n), Some(v)) = (p.name, p.version) {
            out.entry(norm_crate(&n)).or_default().insert(v);
        }
    }
    Some(out)
}

/// `current`, `other-version`, `unpinned`, or `-` when there is no lock, no crate, or
/// the lock does not hold the crate.
pub fn version_tag(
    krate: Option<&str>,
    version: Option<&str>,
    lock: Option<&Versions>,
) -> &'static str {
    let (Some(lock), Some(krate)) = (lock, krate) else {
        return "-";
    };
    if version == Some(UNPINNED) {
        return UNPINNED;
    }
    match lock.get(krate) {
        None => "-",
        Some(held) if version.is_some_and(|v| held.contains(v)) => "current",
        Some(_) => "other-version",
    }
}

/// The numeric prefix of a version, for ordering; `None` when it has none.
pub fn version_key(version: &str) -> Option<Vec<u64>> {
    let v = version.strip_prefix('v').unwrap_or(version);
    let prefix: String = v
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let parts: Option<Vec<u64>> = prefix
        .trim_end_matches('.')
        .split('.')
        .map(|p| p.parse().ok())
        .collect();
    parts.filter(|p| !p.is_empty())
}
