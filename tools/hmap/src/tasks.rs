//! The hobby tasks and aspects behind branches and worktrees, with the state their notes
//! record.

use std::path::{Component, Path, PathBuf};
use std::process::Command;

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Open,
    /// Waiting on something that has not happened yet.
    Blocked,
    /// Parked by choice.
    Backlog,
    /// Finished or dropped. A reported aspect is not: it is in the state of its task.
    Done,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Open => "open",
            State::Blocked => "blocked",
            State::Backlog => "backlog",
            State::Done => "done",
        }
    }
}

/// The tasks recorded in a notes tree laid out `<project>/<topic>/<task>`.
#[derive(Debug, Clone)]
pub struct Tasks {
    home: PathBuf,
    today: String,
}

impl Tasks {
    pub fn of_user() -> Self {
        let today = Command::new("date").arg("+%F").output();
        let today = today.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
        Tasks {
            home: std::env::home_dir().unwrap_or_default(),
            today: today.unwrap_or_default(),
        }
    }

    fn notes(&self) -> PathBuf {
        self.home.join("fun_repos/hobby-mimisbrunnr/notes")
    }

    /// The state of the task or aspect whose worktree is at `root`; none for any other
    /// directory and for a task without notes.
    pub fn of_checkout(&self, root: &Path) -> Option<State> {
        let parts = |under: &str| -> Option<Vec<String>> {
            let rest = root.strip_prefix(self.home.join(under)).ok()?;
            let names = rest.components().map(|c| match c {
                Component::Normal(name) => name.to_str().map(str::to_string),
                _ => None,
            });
            names.collect()
        };
        let (parts, length) = match parts("fun_worktrees") {
            Some(parts) => (parts, 3),
            None => (parts("fun_aspects")?, 4),
        };
        if parts.len() != length {
            return None;
        }
        let mut parts = parts.into_iter();
        let task: PathBuf = parts.by_ref().take(3).collect();
        self.state(&self.notes().join(task), parts.next().as_deref())
    }

    /// The state of the task or aspect of `project` that works on `branch`, called
    /// `<task>` or `<task>@<aspect>`.
    pub fn of_branch(&self, project: &str, branch: &str) -> Option<State> {
        let (task, aspect) = match branch.split_once('@') {
            Some((task, aspect)) => (task, Some(aspect)),
            None => (branch, None),
        };
        if task.is_empty() || task.contains('/') || task.starts_with('.') {
            return None;
        }
        let topics = std::fs::read_dir(self.notes().join(project)).ok()?;
        topics
            .flatten()
            .find_map(|topic| self.state(&topic.path().join(task), aspect))
    }

    fn state(&self, task: &Path, aspect: Option<&str>) -> Option<State> {
        let read = |file: PathBuf| -> Option<Value> {
            serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
        };
        let record = read(task.join("task.json"))?;
        let aspect = aspect.and_then(|a| read(task.join("aspects").join(a).join("aspect.json")));
        let aspect_state = aspect.as_ref().and_then(|a| a.get("state")?.as_str());
        let is = |name: &str| record.get(name).and_then(Value::as_bool) == Some(true);
        Some(
            if is("done") || matches!(aspect_state, Some("done" | "closed")) {
                State::Done
            } else if is("backlog") {
                State::Backlog
            } else if record.get("blocked").is_some_and(|b| self.is_waiting(b)) {
                State::Blocked
            } else {
                State::Open
            },
        )
    }

    fn is_waiting(&self, block: &Value) -> bool {
        let field = |name: &str| block.get(name).and_then(Value::as_str);
        let is_over = field("pr_state") == Some("MERGED")
            || field("until").is_some_and(|until| until <= self.today.as_str());
        !block.is_null() && !is_over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_checkout_has_the_state_its_notes_record() {
        let home = std::env::temp_dir().join(format!("hmap-tasks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let tasks = Tasks {
            home: home.clone(),
            today: "2026-12-23".to_string(),
        };
        let write = |path: &str, text: &str| {
            let file = tasks.notes().join("city").join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        write("t/open/task.json", r#"{"done":false,"blocked":null}"#);
        write("t/open/aspects/a/aspect.json", r#"{"state":"reported"}"#);
        write("t/open/aspects/b/aspect.json", r#"{"state":"active"}"#);
        write("t/open/aspects/c/aspect.json", r#"{"state":"done"}"#);
        write("t/over/aspects/a/aspect.json", r#"{"state":"reported"}"#);
        write("t/over/task.json", r#"{"done":true,"backlog":true}"#);
        write("t/parked/task.json", r#"{"done":false,"backlog":true}"#);
        write("t/waits/task.json", r#"{"blocked":{"until":"2026-12-24"}}"#);
        write("t/ready/task.json", r#"{"blocked":{"until":"2026-12-23"}}"#);
        write(
            "t/merged/task.json",
            r#"{"blocked":{"pr":"u","pr_state":"MERGED"}}"#,
        );
        for (branch, state) in [
            ("open", Some(State::Open)),
            ("open@a", Some(State::Open)),
            ("open@c", Some(State::Done)),
            ("over@a", Some(State::Done)),
            ("open@b", Some(State::Open)),
            ("over", Some(State::Done)),
            ("parked", Some(State::Backlog)),
            ("waits", Some(State::Blocked)),
            ("ready", Some(State::Open)),
            ("merged", Some(State::Open)),
            ("unknown", None),
        ] {
            assert_eq!(tasks.of_branch("city", branch), state, "{branch}");
        }
        let at = |path: &str| tasks.of_checkout(&home.join(path));
        assert_eq!(at("fun_worktrees/city/t/over"), Some(State::Done));
        assert_eq!(at("fun_aspects/city/t/open/c"), Some(State::Done));
        assert_eq!(at("fun_aspects/city/t/open"), None);
        assert_eq!(at("elsewhere/city/t/over"), None);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
