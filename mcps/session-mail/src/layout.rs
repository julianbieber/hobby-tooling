//! Where the sessions of a task live on disk, and so which task a directory belongs to
//! and what the session in it is called.

use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// The mail name of the session in the task's own worktree.
pub const MAIN: &str = "main";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskId {
    pub project: String,
    pub topic: String,
    pub task: String,
}

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}/{}", self.project, self.topic, self.task)
    }
}

/// One session's place: the task, and its mail name in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seat {
    pub task: TaskId,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct Layout {
    worktrees: PathBuf,
    aspects: PathBuf,
    notes: PathBuf,
}

impl Layout {
    pub fn under(home: &Path) -> Self {
        Self {
            worktrees: home.join("fun_worktrees"),
            aspects: home.join("fun_aspects"),
            notes: home.join("fun_repos/hobby-mimisbrunnr/notes"),
        }
    }

    /// `None` outside every task and aspect worktree.
    pub fn seat_of(&self, dir: &Path) -> Option<Seat> {
        if let Ok(rest) = dir.strip_prefix(&self.aspects) {
            let [project, topic, task, name] = leading(rest)?;
            return Some(Seat {
                task: TaskId {
                    project,
                    topic,
                    task,
                },
                name,
            });
        }
        let [project, topic, task] = leading(dir.strip_prefix(&self.worktrees).ok()?)?;
        Some(Seat {
            task: TaskId {
                project,
                topic,
                task,
            },
            name: MAIN.to_owned(),
        })
    }

    /// Every name mail in this task can go to: `main`, and each aspect in its notes,
    /// started or not.
    pub fn names(&self, id: &TaskId) -> Vec<String> {
        let dir = self
            .notes
            .join(&id.project)
            .join(&id.topic)
            .join(&id.task)
            .join("aspects");
        let mut names: Vec<String> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().join("aspect.json").is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        names.sort();
        names.insert(0, MAIN.to_owned());
        names
    }
}

fn leading<const N: usize>(path: &Path) -> Option<[String; N]> {
    let parts: Vec<String> = path
        .components()
        .take(N)
        .map(|c| match c {
            Component::Normal(s) => OsStr::to_str(s).map(str::to_owned),
            _ => None,
        })
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seat(dir: &str) -> Option<(String, String)> {
        Layout::under(Path::new("/h"))
            .seat_of(Path::new(dir))
            .map(|s| (s.task.to_string(), s.name))
    }

    #[test]
    fn a_directory_names_its_session() {
        assert_eq!(
            seat("/h/fun_worktrees/p/t/k/src"),
            Some(("p/t/k".into(), "main".into()))
        );
        assert_eq!(
            seat("/h/fun_aspects/p/t/k/api"),
            Some(("p/t/k".into(), "api".into()))
        );
    }

    #[test]
    fn a_directory_outside_a_task_has_no_session() {
        assert_eq!(seat("/h/fun_worktrees/p/t"), None);
        assert_eq!(seat("/h/fun_aspects/p/t/k"), None);
        assert_eq!(seat("/h/fun_repos/p"), None);
    }

    #[test]
    fn names_are_main_and_the_recorded_aspects() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = Layout::under(tmp.path());
        let aspects = tmp
            .path()
            .join("fun_repos/hobby-mimisbrunnr/notes/p/t/k/aspects");
        fs::create_dir_all(aspects.join("api")).unwrap();
        fs::create_dir_all(aspects.join("stray")).unwrap();
        fs::write(aspects.join("api/aspect.json"), "{}").unwrap();
        let id = layout
            .seat_of(&tmp.path().join("fun_worktrees/p/t/k"))
            .unwrap()
            .task;
        assert_eq!(layout.names(&id), ["main", "api"]);
    }
}
