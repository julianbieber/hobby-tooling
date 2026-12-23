//! How far the pages of a map are behind the committed code they describe, read from the
//! git history of the mapped directory. Uncommitted changes do not count.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use crate::map::INDEX;
use crate::page::{Page, Target};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Added,
    Removed,
    Edited,
}

pub type Changes = BTreeMap<String, Change>;

/// What git prints for `args` in `dir`, without the last line break; none when it fails.
pub fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

/// The commit checked out in `dir`; none outside a git repository and in one without
/// commits.
pub fn head(dir: &Path) -> Option<String> {
    git(dir, &["rev-parse", "--short=12", "--verify", "HEAD"])
}

/// How many commits `head` has that `commit` does not; none when `commit` is not in the
/// repository of `dir`.
pub fn commits_since(dir: &Path, commit: &str, head: &str) -> Option<usize> {
    if commit.is_empty() || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    git(dir, &["rev-list", "--count", &format!("{commit}..{head}")])?
        .parse()
        .ok()
}

fn changes(dir: &Path, commit: &str, head: &str) -> Option<Changes> {
    if commit.is_empty() || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let listed = git(
        dir,
        &[
            "diff",
            "--name-status",
            "--no-renames",
            "--relative",
            "-z",
            commit,
            head,
        ],
    )?;
    Some(read_changes(&listed))
}

/// Reads what `git diff --name-status --no-renames -z` lists.
pub fn read_changes(listed: &str) -> Changes {
    let mut fields = listed.split('\0');
    let mut changes = Changes::new();
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        let change = match status {
            "A" => Change::Added,
            "D" => Change::Removed,
            _ => Change::Edited,
        };
        changes.insert(path.to_string(), change);
    }
    changes
}

/// Why each page that is behind `head` is so, by page name. A page is behind when a file it
/// links to changed after the page's commit or when that commit is missing or unknown; the
/// index page also when files were added to `dir` or removed from it. Files under
/// `location` are not code.
pub fn reasons(
    dir: &Path,
    location: &Path,
    head: &str,
    pages: &BTreeMap<String, Page>,
) -> BTreeMap<String, Vec<String>> {
    let own = location.strip_prefix(dir).ok();
    let mut known: BTreeMap<&str, Option<Changes>> = BTreeMap::new();
    let mut behind = BTreeMap::new();
    for (name, page) in pages {
        let found = match page.commit.as_deref() {
            None => vec!["it does not say which commit it was checked against".to_string()],
            Some(commit) => {
                let changes = known.entry(commit).or_insert_with(|| {
                    let mut changes = changes(dir, commit, head)?;
                    changes
                        .retain(|path, _| own.is_none_or(|own| !Path::new(path).starts_with(own)));
                    Some(changes)
                });
                match changes {
                    None => vec![format!("its commit {commit} is not in this repository")],
                    Some(changes) => page_reasons(name, page, changes),
                }
            }
        };
        if !found.is_empty() {
            behind.insert(name.clone(), found);
        }
    }
    behind
}

fn page_reasons(name: &str, page: &Page, changes: &Changes) -> Vec<String> {
    let mut found = Vec::new();
    for (_, target) in &page.links {
        let Target::Code { path, .. } = target else {
            continue;
        };
        let linked = path.trim_start_matches("./");
        let changed = changes.keys().any(|c| Path::new(c).starts_with(linked));
        let reason = format!("{path} changed");
        if changed && !found.contains(&reason) {
            found.push(reason);
        }
    }
    if name == INDEX {
        let count = |kind| changes.values().filter(|c| **c == kind).count();
        for (number, what) in [
            (count(Change::Added), "added"),
            (count(Change::Removed), "removed"),
        ] {
            if number > 0 {
                let files = if number == 1 { "file" } else { "files" };
                found.push(format!("{number} {files} {what}"));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::Map;
    use std::path::PathBuf;

    struct Repo(PathBuf);

    impl Repo {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("hmap-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let repo = Repo(dir);
            repo.write("map/.keep", "");
            assert!(git(&repo.0, &["init", "-q"]).is_some());
            repo
        }

        fn write(&self, path: &str, text: &str) {
            let file = self.0.join(path);
            let parent = file.parent().map(std::fs::create_dir_all);
            assert!(parent.is_some_and(|made| made.is_ok()));
            assert!(std::fs::write(file, text).is_ok());
        }

        fn commit(&self) -> String {
            assert!(git(&self.0, &["add", "-A"]).is_some());
            let identity = ["-c", "user.name=t", "-c", "user.email=t@t"];
            let quiet = [
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "c",
                "--no-verify",
            ];
            assert!(git(&self.0, &[&identity[..], &quiet[..]].concat()).is_some());
            head(&self.0).unwrap_or_default()
        }

        fn drift(&self) -> BTreeMap<String, Vec<String>> {
            Map::load(&self.0, &self.0.join("map"))
                .map(|m| m.drift)
                .unwrap_or_default()
        }
    }

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_pages_that_link_to_changed_code_fall_behind() {
        let repo = Repo::new("changed");
        repo.write("src/a.rs", "fn a() {}");
        repo.write("src/b.rs", "fn b() {}");
        let first = repo.commit();
        for (page, link) in [("index", "src"), ("a", "src/a.rs#a"), ("b", "src/b.rs")] {
            let text = format!("---\ncommit: {first}\n---\n[x]({link}) [y]({link})");
            repo.write(&format!("map/{page}.md"), &text);
        }
        repo.commit();
        assert_eq!(repo.drift(), BTreeMap::new());

        repo.write("src/a.rs", "fn a() { }");
        assert_eq!(repo.drift(), BTreeMap::new());

        repo.write("src/c.rs", "");
        repo.commit();
        let expected = [
            ("a", vec!["src/a.rs changed"]),
            ("index", vec!["src changed", "1 file added"]),
        ];
        let expected = expected.map(|(page, why)| {
            let why = why.into_iter().map(str::to_string).collect();
            (page.to_string(), why)
        });
        assert_eq!(repo.drift(), BTreeMap::from(expected));
    }

    #[test]
    fn a_page_without_a_usable_commit_is_behind() {
        let repo = Repo::new("unknown");
        repo.write("map/none.md", "text");
        repo.write("map/gone.md", "---\ncommit: 0123456789ab\n---\n");
        repo.write("map/option.md", "---\ncommit: --output=x\n---\n");
        assert_eq!(repo.drift(), BTreeMap::new());
        repo.commit();
        let pages: Vec<String> = repo.drift().into_keys().collect();
        assert_eq!(pages, ["gone", "none", "option"]);
    }
}
