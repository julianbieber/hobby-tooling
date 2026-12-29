//! Which files the user has in front of them in Helix, read off the screens of the zellij
//! panes beside the caller. Helix reports this nowhere, so what is found is what its
//! statusline and buffer line show.

use std::path::{Path, PathBuf};
use std::process::Command;

use regex::Regex;
use serde::Deserialize;

use crate::Error;

const STATUSLINE: &str = r"^(?P<mode> (?:NORMAL|INSERT|SELECT) | {8})(?P<middle>.*) (?:1 sel|\d+/\d+ sels)  (?P<line>\d+):(?P<column>\d+) ";
const DIAGNOSTICS: &str = r"(?:● \d+ )+$";
const SPINNER_FRAMES: std::ops::RangeInclusive<char> = '\u{2800}'..='\u{28FF}';

/// One Helix split, as its statusline describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Split {
    /// The file name as shown, which a narrow split cuts off at the end.
    pub name: String,
    pub line: usize,
    pub column: usize,
    /// Whether the cursor is in this split.
    pub focused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum File {
    Known(PathBuf),
    /// The name shown belongs to no file on disk: it was cut off, or never saved.
    /// `candidates` are the files it may stand for.
    Unclear {
        shown: String,
        candidates: Vec<PathBuf>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Focus {
    pub file: File,
    pub line: usize,
    pub column: usize,
    /// Whether the cursor of its Helix is in this file.
    pub focused: bool,
}

#[derive(Deserialize)]
struct Pane {
    id: u32,
    is_plugin: bool,
    tab_id: Option<u32>,
    pane_command: Option<String>,
    pane_cwd: Option<PathBuf>,
}

impl Pane {
    fn runs_helix(&self) -> bool {
        self.pane_command
            .as_deref()
            .and_then(|c| c.split_whitespace().next())
            .and_then(|program| Path::new(program).file_name())
            .is_some_and(|name| name == "hx")
    }
}

/// The files on screen in the Helix panes of the caller's zellij tab, the focused split of
/// each pane first. Empty outside zellij and in a tab without Helix.
pub fn on_screen() -> Result<Vec<Focus>, Error> {
    let own = std::env::var("ZELLIJ_PANE_ID")
        .ok()
        .and_then(|id| id.parse::<u32>().ok());
    let (Some(own), Ok(session)) = (own, std::env::var("ZELLIJ_SESSION_NAME")) else {
        return Ok(Vec::new());
    };
    let json = zellij(&session, &["list-panes", "-a", "--json"])?;
    let mut found = Vec::new();
    for pane in helix_panes(&json, own)? {
        let target = format!("terminal_{}", pane.id);
        let screen = zellij(&session, &["dump-screen", "--pane-id", &target])?;
        let cwd = pane.pane_cwd.unwrap_or_default();
        let mut splits = splits(&screen)?;
        splits.sort_by_key(|s| !s.focused);
        let open = open_buffers(&screen);
        found.extend(splits.into_iter().map(|split| Focus {
            file: resolve(&split.name, &cwd, &open),
            line: split.line,
            column: split.column,
            focused: split.focused,
        }));
    }
    Ok(found)
}

fn helix_panes(json: &str, own: u32) -> Result<Vec<Pane>, Error> {
    let panes: Vec<Pane> =
        serde_json::from_str(json).map_err(|e| Error::Failed(format!("zellij panes: {e}")))?;
    let tab = panes
        .iter()
        .find(|p| !p.is_plugin && p.id == own)
        .and_then(|p| p.tab_id);
    Ok(panes
        .into_iter()
        .filter(|p| !p.is_plugin && p.id != own && p.tab_id == tab && p.runs_helix())
        .collect())
}

fn zellij(session: &str, args: &[&str]) -> Result<String, Error> {
    let out = Command::new("zellij")
        .args(["--session", session, "action"])
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(Error::Failed(format!(
            "zellij action {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The splits in a dump of a Helix screen, scratch buffers left out. Understands a
/// statusline of mode and spinner, then the file name, then diagnostics, selections and
/// position; any other arrangement yields no splits.
pub fn splits(screen: &str) -> Result<Vec<Split>, Error> {
    let compile = |p| Regex::new(p).map_err(|e| Error::Failed(e.to_string()));
    let (statusline, diagnostics) = (compile(STATUSLINE)?, compile(DIAGNOSTICS)?);
    Ok(screen
        .lines()
        .flat_map(|row| row.split('│'))
        .filter_map(|segment| {
            let found = statusline.captures(segment)?;
            let middle = diagnostics.replace(found.name("middle")?.as_str(), "");
            let name = middle.trim_start_matches(|c| SPINNER_FRAMES.contains(&c));
            Some(Split {
                name: name.trim().to_owned(),
                line: found.name("line")?.as_str().parse().ok()?,
                column: found.name("column")?.as_str().parse().ok()?,
                focused: !found.name("mode")?.as_str().trim().is_empty(),
            })
        })
        .filter(|split| split.name != "[scratch]")
        .collect())
}

fn open_buffers(screen: &str) -> Vec<String> {
    screen
        .lines()
        .next()
        .unwrap_or_default()
        .split("  ")
        .map(|name| name.trim().trim_end_matches("[+]").to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

fn resolve(shown: &str, cwd: &Path, open: &[String]) -> File {
    let path = match (shown.strip_prefix("~/"), std::env::home_dir()) {
        (Some(below), Some(home)) => home.join(below),
        _ => cwd.join(shown),
    };
    if path.is_file() {
        return File::Known(path);
    }
    let mut candidates: Vec<PathBuf> = repo_files(cwd)
        .iter()
        .filter(|file| file.starts_with(shown) && is_open(file, open))
        .map(|file| cwd.join(file))
        .collect();
    match candidates.pop() {
        Some(only) if candidates.is_empty() && !shown.is_empty() => File::Known(only),
        last => {
            candidates.extend(last);
            File::Unclear {
                shown: shown.to_owned(),
                candidates,
            }
        }
    }
}

fn is_open(file: &str, open: &[String]) -> bool {
    Path::new(file)
        .file_name()
        .is_some_and(|name| open.iter().any(|o| name == o.as_str()))
}

fn repo_files(cwd: &Path) -> Vec<String> {
    Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .split_terminator('\0')
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const THREE_SPLITS: &str = " skill.md  main.rs[+]  grammar.md\n   20  text │   26    stale 3:4 │   21  changes\n                              1 sel  20:1  LF  markdown │        ⣾               tools/hre  1 sel  5:1  LF  rust │ NORMAL                     l  1 sel  1:1  LF  markdown\n";

    fn repo(name: &str, files: &[&str]) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("hresearch-focus-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["init", "-q"])
            .status()
            .unwrap();
        for file in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        root
    }

    #[test]
    fn a_single_window_yields_its_file_and_cursor() {
        let screen = " NORMAL                               assets/shaders/galaxy.wesl                1 sel  42:64  LF  wesl\n";
        assert_eq!(
            splits(screen).unwrap(),
            [Split {
                name: "assets/shaders/galaxy.wesl".into(),
                line: 42,
                column: 64,
                focused: true
            }]
        );
    }

    #[test]
    fn every_split_is_found_and_only_the_one_with_a_mode_is_focused() {
        let found: Vec<_> = splits(THREE_SPLITS)
            .unwrap()
            .into_iter()
            .map(|s| (s.name, s.line, s.focused))
            .collect();
        assert_eq!(
            found,
            [
                (String::new(), 20, false),
                ("tools/hre".into(), 5, false),
                ("l".into(), 1, true)
            ]
        );
    }

    #[test]
    fn diagnostics_and_several_selections_are_not_part_of_the_name() {
        let screen = " SELECT ⣾      src/my file.rs      ● 2 ● 1  2/3 sels  7:9  LF  rust";
        let found = splits(screen).unwrap();
        assert_eq!(found[0].name, "src/my file.rs");
        assert_eq!((found[0].line, found[0].column), (7, 9));
    }

    #[test]
    fn a_scratch_buffer_is_left_out() {
        let screen = " NORMAL            [scratch]            1 sel  1:1  LF  text";
        assert_eq!(splits(screen).unwrap(), []);
    }

    #[test]
    fn a_cut_name_resolves_to_the_only_open_file_it_can_stand_for() {
        let root = repo("cut", &["tools/a/main.rs", "tools/a/lib.rs", "src/main.rs"]);
        let file = resolve("tools/", &root, &open_buffers(THREE_SPLITS));
        assert_eq!(file, File::Known(root.join("tools/a/main.rs")));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_ambiguous_cut_name_keeps_every_candidate() {
        let root = repo("ambiguous", &["tools/a/main.rs", "tools/b/main.rs"]);
        let file = resolve("tools/", &root, &open_buffers(THREE_SPLITS));
        assert_eq!(
            file,
            File::Unclear {
                shown: "tools/".into(),
                candidates: vec![root.join("tools/a/main.rs"), root.join("tools/b/main.rs")]
            }
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_name_cut_to_nothing_is_never_certain() {
        let root = repo("nothing", &["src/main.rs"]);
        let file = resolve("", &root, &open_buffers(THREE_SPLITS));
        assert_eq!(
            file,
            File::Unclear {
                shown: String::new(),
                candidates: vec![root.join("src/main.rs")]
            }
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_helix_panes_of_the_callers_tab_count() {
        let json = r#"[
            {"id":0,"is_plugin":false,"tab_id":0,"pane_command":"claude","pane_cwd":"/w"},
            {"id":1,"is_plugin":false,"tab_id":0,"pane_command":"/usr/bin/hx a.rs","pane_cwd":"/w"},
            {"id":2,"is_plugin":false,"tab_id":1,"pane_command":"hx","pane_cwd":"/w"},
            {"id":1,"is_plugin":true,"tab_id":0,"pane_command":null,"pane_cwd":null}
        ]"#;
        let ids: Vec<u32> = helix_panes(json, 0).unwrap().iter().map(|p| p.id).collect();
        assert_eq!(ids, [1]);
    }
}
