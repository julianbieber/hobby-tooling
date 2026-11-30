//! Where the hobby trees and the research cache are, and which task a directory belongs to.

use std::path::{Path, PathBuf};

/// The file extension of a rendered research file.
pub const EXT: &str = "hresearch";

/// The roots everything else is found under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    home: PathBuf,
    cache: PathBuf,
}

impl Layout {
    /// From `$HOME`, and `$XDG_CACHE_HOME` when it is set and not empty.
    pub fn from_env() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let cache = std::env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".cache"));
        Self::new(home, cache)
    }

    pub fn new(home: PathBuf, cache: PathBuf) -> Self {
        Self { home, cache }
    }

    pub fn notes(&self) -> PathBuf {
        self.home.join("fun_repos/hobby-mimisbrunnr/notes")
    }

    pub fn worktrees(&self) -> PathBuf {
        self.home.join("fun_worktrees")
    }

    pub fn aspects(&self) -> PathBuf {
        self.home.join("fun_aspects")
    }

    /// `<cache>/hresearch`, holding the index and the source store.
    pub fn cache(&self) -> PathBuf {
        self.cache.join("hresearch")
    }

    pub fn index_path(&self) -> PathBuf {
        self.cache().join("index.sqlite")
    }

    /// The notes directory of the task or aspect `cwd` lies in: a task worktree, an
    /// aspect worktree, or the task's notes directory itself. `None` when the directory
    /// is in none of them, or the notes directory does not exist.
    pub fn notes_dir_of(&self, cwd: &Path) -> Option<PathBuf> {
        if let Ok(rel) = cwd.strip_prefix(self.aspects()) {
            let parts = parts(rel);
            if let [p, t, task, name, ..] = parts.as_slice() {
                let candidate = self
                    .notes()
                    .join(p)
                    .join(t)
                    .join(task)
                    .join("aspects")
                    .join(name);
                return candidate.is_dir().then_some(candidate);
            }
        }
        [self.worktrees(), self.notes()].iter().find_map(|base| {
            let rel = cwd.strip_prefix(base).ok()?;
            let parts = parts(rel);
            let [p, t, task, ..] = parts.as_slice() else {
                return None;
            };
            let candidate = self.notes().join(p).join(t).join(task);
            candidate.is_dir().then_some(candidate)
        })
    }

    /// The task or aspect worktree `cwd` lies in.
    pub fn worktree_root(&self, cwd: &Path) -> Option<PathBuf> {
        [(self.worktrees(), 3), (self.aspects(), 4)]
            .into_iter()
            .find_map(|(base, depth)| {
                let rel = cwd.strip_prefix(&base).ok()?;
                let parts = parts(rel);
                let head = parts.get(..depth)?;
                Some(head.iter().fold(base, |acc, p| acc.join(p)))
            })
    }

    /// The file a link target names: a card `<project>/<topic>/<task>/<stem>` is its
    /// rendered research file, anything else is that path under the notes tree. `None`
    /// for a target that is empty, absolute, or climbs out of the notes tree.
    pub fn link_path(&self, target: &str) -> Option<PathBuf> {
        let segments = link_segments(target)?;
        let notes = self.notes();
        Some(match segments.as_slice() {
            [p, t, task, stem] if !stem.contains('.') => notes
                .join(p)
                .join(t)
                .join(task)
                .join("research")
                .join(format!("{stem}.{EXT}")),
            _ => segments.iter().fold(notes, |acc, s| acc.join(s)),
        })
    }

    /// Whether a link target can be linked to: a card once `hresearch new` has made its
    /// sources directory, so cards of one run may link to each other before all of them
    /// are rendered; any other notes file once it exists.
    pub fn link_exists(&self, target: &str) -> bool {
        let Some(path) = self.link_path(target) else {
            return false;
        };
        if is_card_target(target) {
            let (dir, _) = card_paths(&path);
            dir.is_dir()
        } else {
            path.is_file()
        }
    }

    /// The project a worktree root belongs to.
    pub fn project_of(&self, root: &Path) -> Option<String> {
        [self.worktrees(), self.aspects()].iter().find_map(|base| {
            let rel = root.strip_prefix(base).ok()?;
            parts(rel).into_iter().next()
        })
    }
}

pub fn is_card_target(target: &str) -> bool {
    link_segments(target)
        .is_some_and(|s| matches!(s.as_slice(), [_, _, _, stem] if !stem.contains('.')))
}

fn link_segments(target: &str) -> Option<Vec<&str>> {
    let segments: Vec<&str> = target.split('/').collect();
    let valid = !target.trim().is_empty()
        && target.trim() == target
        && segments
            .iter()
            .all(|s| !s.is_empty() && *s != "." && *s != "..");
    valid.then_some(segments)
}

fn parts(rel: &Path) -> Vec<String> {
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect()
}

/// A card named either by its sources directory or by its rendered file, as
/// `(sources dir, rendered file)`.
pub fn card_paths(arg: &Path) -> (PathBuf, PathBuf) {
    if arg.is_dir() {
        let name = arg
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let research = arg.parent().and_then(Path::parent).unwrap_or(Path::new(""));
        (arg.to_path_buf(), research.join(format!("{name}.{EXT}")))
    } else {
        let stem = arg
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let research = arg.parent().unwrap_or(Path::new(""));
        (research.join("sources").join(stem), arg.to_path_buf())
    }
}
