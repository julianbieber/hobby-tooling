//! What a map can be pointed at: the worktrees of its repository and the open pull
//! requests, sorted under the tasks they belong to.

use std::path::{Path, PathBuf};

use crate::diff::{self, Pointer, Pr, Subject};
use crate::drift::{self, git};
use crate::tasks::{Session, State, Task};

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
    /// How far it is from main.
    pub size: String,
    /// The branch, and none for a detached worktree.
    pub branch: Option<String>,
    /// The number of its open pull request.
    pub pr: Option<u64>,
}

/// The worktrees, those that differ from main first.
pub fn from_worktrees(dir: &Path) -> Result<Vec<Offer>, String> {
    let offers = worktrees(dir)?.into_iter().filter_map(|worktree| {
        let head = drift::head(&worktree.root)?;
        let (_, commits) = diff::base(dir, &head)?;
        let status = git(&worktree.root, &["status", "--porcelain"])?;
        let dirty = counted(status.lines().count(), "file");
        let mut facts: Vec<String> = counted(commits, "commit").into_iter().collect();
        facts.extend(dirty.map(|files| format!("{files} not committed")));
        let is_same = facts.is_empty();
        if is_same {
            facts.push("same as main so far".to_string());
        }
        let offer = Offer {
            pointer: Pointer {
                label: worktree.label(),
                subject: Subject::Checkout(worktree.root.clone()),
            },
            size: facts.join(" · "),
            branch: worktree.branch,
            pr: None,
        };
        Some((is_same, offer))
    });
    let mut offers: Vec<(bool, Offer)> = offers.collect();
    offers.sort_by_key(|(is_same, _)| *is_same);
    Ok(offers.into_iter().map(|(_, offer)| offer).collect())
}

/// Adds the open pull requests `prs`. One whose branch is among `offers` already is named
/// there and not offered twice.
pub fn add_prs(offers: &mut Vec<Offer>, prs: &[Pr]) {
    for pr in prs {
        let same = |o: &&mut Offer| o.branch.as_deref() == Some(pr.branch.as_str());
        if let Some(offer) = offers.iter_mut().find(same) {
            offer.pr = Some(pr.number);
            continue;
        }
        offers.push(Offer {
            pointer: pr.pointer(),
            size: "not checked out".to_string(),
            branch: Some(pr.branch.clone()),
            pr: Some(pr.number),
        });
    }
}

/// One line of a card, which can be picked when it has an offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub facts: Vec<String>,
    pub goal: Option<String>,
    pub waiting: Option<String>,
    pub session: Option<Session>,
    pub offer: Option<Offer>,
}

/// A task with what a map can be pointed at in it, or, without a task, what belongs to none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub task: Option<Task>,
    pub rows: Vec<Row>,
}

impl Card {
    fn rank(&self) -> u8 {
        let Some(task) = &self.task else {
            return 10;
        };
        let session = task.any_session();
        let is_here = self.rows.iter().any(|r| r.offer.is_some());
        let has_pr = self
            .rows
            .iter()
            .flat_map(|r| &r.offer)
            .any(|o| o.pr.is_some());
        match task.state {
            State::Done => 9,
            _ if session.is_some_and(|s| s.is_idle) => 0,
            _ if session.is_some() && !task.is_ready && !has_pr => 4,
            _ if !is_here => 8,
            State::Blocked => 6,
            _ if task.is_ready => 2,
            _ if has_pr => 3,
            _ => 5,
        }
    }
}

/// Sorts `offers` under `tasks`. The order is that of `hdash`: a task whose session waits for
/// the user first, a finished one last, and the latest activity first among equals. A finished
/// aspect that is not checked out is left out.
pub fn cards(tasks: &[Task], mut offers: Vec<Offer>) -> Vec<Card> {
    let mut take = |root: &Path, branch: &str| {
        let is_it = |o: &Offer| match &o.pointer.subject {
            Subject::Checkout(at) => at == root,
            Subject::Pr { .. } => o.branch.as_deref() == Some(branch),
        };
        let at = offers.iter().position(is_it)?;
        Some(offers.remove(at))
    };
    let mut cards: Vec<Card> = Vec::new();
    for task in tasks {
        let mut rows = vec![Row {
            name: "whole task".to_string(),
            facts: task.phase.iter().cloned().collect(),
            goal: None,
            waiting: None,
            session: task.session,
            offer: take(&task.root, &task.name),
        }];
        let mut aspects: Vec<_> = task.aspects.iter().collect();
        aspects.sort_by_key(|a| a.is_finished());
        for aspect in aspects {
            let offer = take(&aspect.root, &format!("{}@{}", task.name, aspect.name));
            if offer.is_none() && aspect.is_finished() {
                continue;
            }
            let mut facts = vec![aspect.kind.clone(), aspect.state.clone()];
            facts.extend(aspect.phase.clone());
            facts.retain(|f| !f.is_empty());
            rows.push(Row {
                name: aspect.name.clone(),
                facts,
                goal: aspect.goal.clone(),
                waiting: aspect.waiting.clone(),
                session: aspect.session,
                offer,
            });
        }
        cards.push(Card {
            task: Some(task.clone()),
            rows,
        });
    }
    let rows: Vec<Row> = offers
        .into_iter()
        .map(|offer| Row {
            name: offer.pointer.label.clone(),
            facts: Vec::new(),
            goal: None,
            waiting: None,
            session: None,
            offer: Some(offer),
        })
        .collect();
    if !rows.is_empty() {
        cards.push(Card { task: None, rows });
    }
    let latest = |card: &Card| std::cmp::Reverse(card.task.as_ref().and_then(|t| t.active));
    cards.sort_by_key(|card| (card.rank(), latest(card)));
    cards
}

fn counted(number: usize, what: &str) -> Option<String> {
    match number {
        0 => None,
        1 => Some(format!("1 {what}")),
        _ => Some(format!("{number} {what}s")),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn worktrees_are_read_with_their_branch_unless_detached() {
        let listed = "worktree /a\0HEAD 1\0branch refs/heads/main\0\0worktree /b c\0HEAD 2\0\
                      detached\0\0worktree /d\0HEAD 3\0branch refs/heads/t@x\0\0";
        let labels: Vec<String> = read_worktrees(listed).iter().map(Worktree::label).collect();
        assert_eq!(labels, ["main", "b c", "t@x"]);
    }

    pub fn task(name: &str, state: State) -> Task {
        Task {
            name: name.to_string(),
            topic: "t".to_string(),
            root: PathBuf::from("/w").join(name),
            title: name.to_string(),
            state,
            is_ready: false,
            phase: None,
            waiting: None,
            active: None,
            session: None,
            aspects: Vec::new(),
        }
    }

    pub fn offer(label: &str, root: &str) -> Offer {
        Offer {
            pointer: Pointer {
                label: label.to_string(),
                subject: Subject::Checkout(PathBuf::from(root)),
            },
            size: "1 commit".to_string(),
            branch: Some(label.to_string()),
            pr: None,
        }
    }

    pub fn aspect(task: &str, name: &str, state: &str) -> crate::tasks::Aspect {
        crate::tasks::Aspect {
            name: name.to_string(),
            root: PathBuf::from("/a").join(task).join(name),
            kind: "code".to_string(),
            state: state.to_string(),
            goal: Some(format!("the goal of {name}")),
            phase: None,
            waiting: None,
            session: None,
        }
    }

    #[test]
    fn offers_lie_under_their_task_and_the_rest_comes_last() {
        let mut trams = task("trams", State::Open);
        trams.aspects = vec![
            aspect("trams", "bell", "reported"),
            aspect("trams", "gone", "done"),
            aspect("trams", "later", "open"),
        ];
        let mut asks = task("asks", State::Blocked);
        asks.session = Some(Session {
            is_idle: true,
            since: std::time::UNIX_EPOCH,
        });
        let tasks = [
            task("over", State::Done),
            task("away", State::Open),
            trams,
            asks,
        ];
        let offers = vec![
            offer("trams@bell", "/a/trams/bell"),
            offer("spike", "/x/spike"),
            offer("trams", "/w/trams"),
            offer("over", "/w/over"),
        ];
        let read: Vec<(String, Vec<(String, bool)>)> = cards(&tasks, offers)
            .into_iter()
            .map(|card| {
                let rows = card.rows.into_iter().map(|r| (r.name, r.offer.is_some()));
                (
                    card.task.map(|t| t.name).unwrap_or_default(),
                    rows.collect(),
                )
            })
            .collect();
        let row = |name: &str, is_here| (name.to_string(), is_here);
        let expected = [
            ("asks", vec![row("whole task", false)]),
            (
                "trams",
                vec![
                    row("whole task", true),
                    row("later", false),
                    row("bell", true),
                ],
            ),
            ("away", vec![row("whole task", false)]),
            ("over", vec![row("whole task", true)]),
            ("", vec![row("spike", true)]),
        ];
        assert_eq!(read, expected.map(|(name, rows)| (name.to_string(), rows)));
    }
}
