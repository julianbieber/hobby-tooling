//! The hobby tasks and aspects behind branches and worktrees, with the state their notes
//! record and the agent sessions that work on them.

use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

/// An agent session that runs now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Session {
    /// Whether it waits for the user rather than working.
    pub is_idle: bool,
    pub since: SystemTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aspect {
    pub name: String,
    pub root: PathBuf,
    /// `research` or `code`.
    pub kind: String,
    /// As its record spells it, `active` or `reported` for instance.
    pub state: String,
    pub goal: Option<String>,
    pub phase: Option<String>,
    pub waiting: Option<String>,
    pub session: Option<Session>,
}

impl Aspect {
    pub fn is_finished(&self) -> bool {
        matches!(self.state.as_str(), "reported" | "done" | "closed")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub name: String,
    pub topic: String,
    /// Where its worktree is, or would be.
    pub root: PathBuf,
    /// The title of its issue, else its name.
    pub title: String,
    pub state: State,
    /// Whether what it was blocked on has happened.
    pub is_ready: bool,
    pub phase: Option<String>,
    pub waiting: Option<String>,
    /// When its notes were last added to.
    pub active: Option<SystemTime>,
    /// Its own session, not those of its aspects.
    pub session: Option<Session>,
    pub aspects: Vec<Aspect>,
}

impl Task {
    /// The session that says how the whole task stands: one that waits for the user before
    /// one that works.
    pub fn any_session(&self) -> Option<Session> {
        let aspects = self.aspects.iter().filter_map(|a| a.session);
        let all = self.session.into_iter().chain(aspects);
        all.min_by_key(|s| (!s.is_idle, std::cmp::Reverse(s.since)))
    }
}

struct Running {
    dir: PathBuf,
    session: Session,
}

fn running() -> Vec<Running> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".cache")))
        .unwrap_or_default();
    let files = std::fs::read_dir(base.join("hobby-session-state"));
    let records = files.into_iter().flatten().flatten().filter_map(|file| {
        let is_record = file.path().extension().is_some_and(|e| e == "json");
        let record = json(&file.path()).filter(|_| is_record)?;
        let number = |name: &str| record.get(name).and_then(Value::as_u64);
        let is_live = number("version")? == 1 && start_of(number("pid")?)? == number("pid_start")?;
        is_live.then_some(())?;
        Some(Running {
            dir: PathBuf::from(text(&record, "project_dir")?),
            session: Session {
                is_idle: text(&record, "state")? == "idle",
                since: UNIX_EPOCH + Duration::from_secs(number("since")?),
            },
        })
    });
    let mut records: Vec<Running> = records.collect();
    records.sort_by_key(|r| std::cmp::Reverse(r.session.since));
    records
}

fn start_of(pid: u64) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, after_name) = stat.rsplit_once(')')?;
    after_name.split_whitespace().nth(19)?.parse().ok()
}

fn json(file: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

fn text(value: &Value, name: &str) -> Option<String> {
    value.get(name)?.as_str().map(str::to_string)
}

fn issue_title(notes: &Path) -> Option<String> {
    let issue = std::fs::read_to_string(notes.join("issue.md")).ok()?;
    let title = crate::page::Page::parse("", &issue).title;
    (!title.trim().is_empty()).then_some(title)
}

fn build(record: &Path) -> (Option<String>, Option<String>) {
    let value = json(&record.join("build-task.json")).unwrap_or_default();
    let phase = text(&value, "phase").filter(|p| p != "done");
    (phase, text(&value, "waiting_on"))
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

    /// The tasks of the project whose repository is at `top`, a main checkout or a worktree of
    /// it; none for a repository that is not a hobby project.
    pub fn of_repository(&self, top: &Path) -> Vec<Task> {
        let under = |name: &str| top.strip_prefix(self.home.join(name)).ok();
        let below = under("fun_repos").or_else(|| under("fun_worktrees"));
        let project = below.or_else(|| under("fun_aspects")).and_then(|rest| {
            let first = rest.components().next()?;
            first.as_os_str().to_str().map(str::to_string)
        });
        let Some(project) = project else {
            return Vec::new();
        };
        let running = running();
        let notes = self.notes().join(&project);
        let mut found = Vec::new();
        for (topic, at) in crate::catalog::directories(&notes).unwrap_or_default() {
            for (name, at) in crate::catalog::directories(&at).unwrap_or_default() {
                found.extend(self.task(&project, &topic, name, &at, &running));
            }
        }
        found
    }

    fn task(
        &self,
        project: &str,
        topic: &str,
        name: String,
        notes: &Path,
        running: &[Running],
    ) -> Option<Task> {
        let state = self.state(notes, None)?;
        let record = json(&notes.join("task.json"))?;
        let is_blocked = record.get("blocked").is_some_and(|b| !b.is_null());
        let place = Path::new(project).join(topic).join(&name);
        let root = self.home.join("fun_worktrees").join(&place);
        let on = |root: &Path| running.iter().find(|r| r.dir.starts_with(root));
        let aspects = crate::catalog::directories(&notes.join("aspects")).unwrap_or_default();
        let aspects = aspects.into_iter().filter_map(|(name, at)| {
            let record = json(&at.join("aspect.json"))?;
            let root = self.home.join("fun_aspects").join(&place).join(&name);
            let (phase, waiting) = build(&at);
            Some(Aspect {
                session: on(&root).map(|r| r.session),
                kind: text(&record, "kind").unwrap_or_else(|| "research".to_string()),
                state: text(&record, "state").unwrap_or_default(),
                goal: text(&record, "goal"),
                phase,
                waiting,
                name,
                root,
            })
        });
        let (phase, waiting) = build(notes);
        Some(Task {
            title: issue_title(notes).unwrap_or_else(|| name.clone()),
            topic: topic.to_string(),
            state,
            is_ready: is_blocked && state == State::Open,
            phase,
            waiting,
            active: std::fs::metadata(notes).and_then(|m| m.modified()).ok(),
            session: on(&root).map(|r| r.session),
            aspects: aspects.collect(),
            name,
            root,
        })
    }

    fn state(&self, task: &Path, aspect: Option<&str>) -> Option<State> {
        let read = |file: PathBuf| json(&file);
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
        write("t/open/issue.md", "---\ntitle: \"Trams: a start\"\n---\n");
        write("t/open/build-task.json", r#"{"waiting_on":"an answer"}"#);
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
        let found = tasks.of_repository(&home.join("fun_repos/city"));
        let read: Vec<_> = found
            .iter()
            .map(|t| (t.name.as_str(), t.state, t.is_ready))
            .collect();
        let expected = [
            ("merged", State::Open, true),
            ("open", State::Open, false),
            ("over", State::Done, false),
            ("parked", State::Backlog, false),
            ("ready", State::Open, true),
            ("waits", State::Blocked, false),
        ];
        assert_eq!(read, expected);
        assert_eq!(found[1].title, "Trams: a start");
        assert_eq!(found[1].waiting.as_deref(), Some("an answer"));
        assert_eq!(found[1].aspects.len(), 3);
        assert_eq!(tasks.of_repository(Path::new("/elsewhere/city")), []);
        let at = |path: &str| tasks.of_checkout(&home.join(path));
        assert_eq!(at("fun_worktrees/city/t/over"), Some(State::Done));
        assert_eq!(at("fun_aspects/city/t/open/a"), Some(State::Open));
        assert_eq!(at("fun_aspects/city/t/over/a"), Some(State::Done));
        assert_eq!(at("fun_aspects/city/t/open/c"), Some(State::Done));
        assert_eq!(at("fun_aspects/city/t/open"), None);
        assert_eq!(at("elsewhere/city/t/over"), None);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
