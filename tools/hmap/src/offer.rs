//! What a map can be pointed at: the worktrees of its repository and the open pull
//! requests, each with the state of the task behind it.

use std::path::{Path, PathBuf};

use crate::diff::{self, Pointer, Pr, Subject};
use crate::drift::{self, git};
use crate::tasks::{State, Tasks};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub root: PathBuf,
    /// None for a detached one.
    pub branch: Option<String>,
}

impl Worktree {
    pub fn label(&self) -> String {
        let name = || self.root.file_name()?.to_str().map(str::to_string);
        self.branch.clone().or_else(name).unwrap_or_default()
    }
}

/// The worktrees of the repository of `dir` other than the one `dir` is in.
pub fn worktrees(dir: &Path) -> Result<Vec<Worktree>, String> {
    let listed = git(dir, &["worktree", "list", "--porcelain", "-z"])
        .ok_or_else(|| format!("{} is not in a git repository", dir.display()))?;
    let own = git(dir, &["rev-parse", "--show-toplevel"]).unwrap_or_default();
    let mut found = read_worktrees(&listed);
    found.retain(|w| w.root != Path::new(&own) && w.root.is_dir());
    Ok(found)
}

fn read_worktrees(listed: &str) -> Vec<Worktree> {
    let mut found: Vec<Worktree> = Vec::new();
    for line in listed.split('\0') {
        if let Some(root) = line.strip_prefix("worktree ") {
            found.push(Worktree {
                root: PathBuf::from(root),
                branch: None,
            });
        } else if let Some(branch) = line.strip_prefix("branch refs/heads/")
            && let Some(last) = found.last_mut()
        {
            last.branch = Some(branch.to_string());
        }
    }
    found
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub pointer: Pointer,
    /// What it is and how much of it there is.
    pub detail: String,
    /// The state of the task it belongs to; none when no task is known.
    pub state: Option<State>,
    branch: Option<String>,
}

#[cfg(test)]
impl Offer {
    pub fn new(label: &str, state: Option<State>) -> Self {
        Offer {
            pointer: Pointer {
                label: label.to_string(),
                subject: Subject::Checkout(PathBuf::from("/work").join(label)),
            },
            detail: String::new(),
            state,
            branch: Some(label.to_string()),
        }
    }
}

/// Which offers are shown, by the state of their task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    /// Open and blocked tasks, and what belongs to no task.
    #[default]
    Current,
    Only(State),
    All,
}

impl Filter {
    pub fn next(self) -> Self {
        match self {
            Filter::Current => Filter::Only(State::Blocked),
            Filter::Only(State::Blocked) => Filter::Only(State::Backlog),
            Filter::Only(State::Backlog) => Filter::Only(State::Done),
            Filter::Only(_) => Filter::All,
            Filter::All => Filter::Current,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Filter::Current => "current",
            Filter::Only(state) => state.name(),
            Filter::All => "all",
        }
    }

    pub fn lets_through(self, state: Option<State>) -> bool {
        match self {
            Filter::Current => !matches!(state, Some(State::Backlog | State::Done)),
            Filter::Only(only) => state == Some(only),
            Filter::All => true,
        }
    }
}

/// The worktrees, those that differ from main first.
pub fn from_worktrees(dir: &Path, tasks: &Tasks) -> Result<Vec<Offer>, String> {
    let offers = worktrees(dir)?.into_iter().filter_map(|worktree| {
        let head = drift::head(&worktree.root)?;
        let (_, commits) = diff::base(dir, &head)?;
        let status = git(&worktree.root, &["status", "--porcelain"])?;
        let dirty = status.lines().count();
        let label = worktree.label();
        let is_aspect = label.contains('@');
        let mut facts = vec![if is_aspect { "aspect" } else { "worktree" }.to_string()];
        facts.extend(counted(commits, "commit"));
        facts.extend(counted(dirty, "file").map(|files| format!("{files} not committed")));
        let is_same = commits == 0 && dirty == 0;
        if is_same {
            facts.push("same as main so far".to_string());
        }
        let offer = Offer {
            pointer: Pointer {
                label,
                subject: Subject::Checkout(worktree.root.clone()),
            },
            detail: facts.join(" · "),
            state: tasks.of_checkout(&worktree.root),
            branch: worktree.branch,
        };
        Some((is_same, offer))
    });
    let mut offers: Vec<(bool, Offer)> = offers.collect();
    offers.sort_by_key(|(is_same, _)| *is_same);
    Ok(offers.into_iter().map(|(_, offer)| offer).collect())
}

fn counted(number: usize, what: &str) -> Option<String> {
    match number {
        0 => None,
        1 => Some(format!("1 {what}")),
        _ => Some(format!("{number} {what}s")),
    }
}

/// Adds the open pull requests `prs` of the repository of `dir`. One whose branch is among
/// `offers` already is named there and not offered twice.
pub fn add_prs(offers: &mut Vec<Offer>, prs: &[Pr], dir: &Path, tasks: &Tasks) {
    let project = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    for pr in prs {
        let same = |o: &&mut Offer| o.branch.as_deref() == Some(pr.branch.as_str());
        if let Some(offer) = offers.iter_mut().find(same) {
            offer.detail.push_str(&format!(" · PR #{}", pr.number));
            continue;
        }
        offers.push(Offer {
            pointer: pr.pointer(),
            detail: format!("PR · {} · not checked out", pr.branch),
            state: tasks.of_branch(project, &pr.branch),
            branch: Some(pr.branch.clone()),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worktrees_are_read_with_their_branch_unless_detached() {
        let listed = "worktree /a\0HEAD 1\0branch refs/heads/main\0\0worktree /b c\0HEAD 2\0\
                      detached\0\0worktree /d\0HEAD 3\0branch refs/heads/t@x\0\0";
        let labels: Vec<String> = read_worktrees(listed).iter().map(Worktree::label).collect();
        assert_eq!(labels, ["main", "b c", "t@x"]);
    }

    #[test]
    fn finished_and_parked_tasks_are_offered_only_when_asked_for() {
        let states = [
            None,
            Some(State::Open),
            Some(State::Blocked),
            Some(State::Backlog),
            Some(State::Done),
        ];
        let mut filter = Filter::default();
        let mut seen = Vec::new();
        for _ in 0..5 {
            let shown = states.iter().map(|s| u8::from(filter.lets_through(*s)));
            seen.push((filter.name(), shown.collect::<Vec<_>>()));
            filter = filter.next();
        }
        let expected = [
            ("current", vec![1, 1, 1, 0, 0]),
            ("blocked", vec![0, 0, 1, 0, 0]),
            ("backlog", vec![0, 0, 0, 1, 0]),
            ("done", vec![0, 0, 0, 0, 1]),
            ("all", vec![1, 1, 1, 1, 1]),
        ];
        assert_eq!(seen, expected);
        assert_eq!(filter, Filter::Current);
    }
}
