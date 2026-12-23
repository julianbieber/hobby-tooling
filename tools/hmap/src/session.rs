//! The zellij session a map is explored in: the page in one tab, the agent — Claude or
//! Vibe — in a second, and at most one hx pane beside the page.

use std::collections::BTreeSet;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::diff::{Diff, fingerprint};
use crate::map::Place;

/// What runs the agent of a map: Claude on the hobby or the work account, or Vibe, which
/// has the hobby home only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Account {
    #[default]
    Hobby,
    Work,
    Vibe,
}

impl Account {
    pub const ALL: [Account; 3] = [Account::Hobby, Account::Work, Account::Vibe];

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Account::Hobby => "hobby",
            Account::Work => "work",
            Account::Vibe => "vibe",
        }
    }

    /// The command line that starts the agent, without arguments.
    pub fn command(self) -> &'static [&'static str] {
        match self {
            Account::Hobby => &["chobby"],
            Account::Work => &["env", "-u", "CLAUDE_CONFIG_DIR", "claude"],
            Account::Vibe => &["vibe"],
        }
    }

    fn tab(self) -> &'static str {
        match self {
            Account::Hobby | Account::Work => "claude",
            Account::Vibe => "vibe",
        }
    }
}

/// How the agent of a new session is started.
#[derive(Debug, Clone, Copy)]
pub struct Start<'a> {
    pub account: Account,
    /// Its standing instructions.
    pub guide: &'a str,
    /// What it starts working on right away; nothing without one.
    pub prompt: Option<&'a str>,
    /// The difference the map is read against in this session.
    pub diff: Option<&'a Diff>,
}

const ESCAPE: &str = "27";
const CTRL_S: &str = "19";
const ENTER: &str = "13";
const SETTLE: Duration = Duration::from_millis(150);
const LONGEST_NAME: usize = 40;

fn zellij(args: &[&str]) -> Result<String, String> {
    let out = Command::new("zellij")
        .args(args)
        .output()
        .map_err(|e| format!("zellij: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        let error = String::from_utf8_lossy(&out.stderr);
        Err(format!("zellij: {}", error.trim()))
    }
}

fn detached(args: &[&str]) -> Command {
    let mut command = Command::new("zellij");
    command
        .args(args)
        .env_remove("ZELLIJ")
        .env_remove("ZELLIJ_SESSION_NAME")
        .env_remove("ZELLIJ_PANE_ID");
    command
}

fn session_name(dir: &Path, diff: Option<&str>) -> String {
    let base = dir.file_name().and_then(|n| n.to_str()).unwrap_or("root");
    let safe = |c: char| {
        if c.is_alphanumeric() || "-_".contains(c) {
            c
        } else {
            '-'
        }
    };
    let Some(diff) = diff else {
        let name: String = base.chars().map(safe).take(LONGEST_NAME).collect();
        return format!("hmap-{name}");
    };
    let name: String = format!("{base}-{diff}").chars().map(safe).collect();
    if name.chars().count() <= LONGEST_NAME {
        return format!("hmap-{name}");
    }
    let short: String = name.chars().take(LONGEST_NAME - 7).collect();
    let hash: String = fingerprint(&[name.as_bytes()]).chars().take(6).collect();
    format!("hmap-{short}-{hash}")
}

/// Where what only holds until the next reboot is kept; it may not exist yet.
pub fn runtime() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("hmap")
}

/// The locations of the maps and of the diffs that have a running session.
pub fn open_maps() -> BTreeSet<PathBuf> {
    let list = zellij(&["list-sessions", "--no-formatting"]).unwrap_or_default();
    list.lines()
        .filter(|l| !l.contains("EXITED"))
        .filter_map(|l| l.split_whitespace().next())
        .filter(|name| name.starts_with("hmap-"))
        .filter_map(|name| {
            let shows = std::fs::read_to_string(runtime().join(format!("{name}.shows"))).ok()?;
            shows.lines().nth(1).map(PathBuf::from)
        })
        .collect()
}

/// Ends the session that shows `dir` with `diff`, if there is one.
pub fn end(dir: &Path, diff: &Diff) -> Result<(), String> {
    let session = session_name(dir, Some(diff.name()));
    let shows = std::fs::read_to_string(runtime().join(format!("{session}.shows")));
    let is_it = shows.is_ok_and(|s| s.lines().nth(1).map(Path::new) == Some(&diff.location));
    if !is_it || is_live(&session).is_none() {
        return Ok(());
    }
    zellij(&["delete-session", "--force", &session]).map(|_| ())
}

fn is_live(session: &str) -> Option<bool> {
    let list = zellij(&["list-sessions", "--no-formatting"]).ok()?;
    let line = list
        .lines()
        .find(|l| l.split_whitespace().next() == Some(session))?;
    Some(!line.contains("EXITED"))
}

fn quoted(text: &str) -> String {
    Value::from(text).to_string()
}

fn agent_words(location: &str, start: &Start) -> Vec<String> {
    let mut words: Vec<String> = start
        .account
        .command()
        .iter()
        .map(|w| w.to_string())
        .collect();
    words.extend(["--add-dir", location].map(String::from));
    for dir in start.diff.iter().flat_map(|d| [&d.location, &d.code]) {
        words.extend(["--add-dir".to_string(), dir.display().to_string()]);
    }
    match start.account {
        Account::Hobby | Account::Work => {
            words.extend(["--append-system-prompt", start.guide].map(String::from));
            words.extend(start.prompt.map(String::from));
        }
        Account::Vibe => words.push(match start.prompt {
            Some(prompt) => format!("{}\n\n{prompt}", start.guide),
            None => start.guide.to_string(),
        }),
    }
    words
}

fn layout(program: &str, dir: &str, location: &str, start: &Start) -> String {
    let mut words = agent_words(location, start).into_iter().map(|w| quoted(&w));
    let command = words.next().unwrap_or_default();
    let args = words.collect::<Vec<_>>().join(" ");
    let [program, dir, location] = [program, dir, location].map(quoted);
    let agent = quoted(start.account.tab());
    let diff = start
        .diff
        .map(|d| format!(" \"--diff\" {}", quoted(d.name())));
    let diff = diff.unwrap_or_default();
    format!(
        "layout {{
    default_tab_template {{
        children
        pane size=1 borderless=true {{
            plugin location=\"compact-bar\"
        }}
    }}
    tab name=\"map\" focus=true {{
        pane name=\"map\" cwd={dir} command={program} {{
            args \"view\" {dir} \"--map\" {location}{diff}
        }}
    }}
    tab name={agent} {{
        pane name={agent} cwd={dir} command={command} {{
            args {args}
        }}
    }}
}}
"
    )
}

/// Puts this terminal in the session for `dir` and the diff it starts with, creating it when absent. Inside another
/// zellij session the client is switched over; anywhere else this process is replaced.
/// Returns only on error or after switching. A running session for another directory of
/// the same name, another map or another account is an error.
pub fn enter(dir: &Path, location: &Path, start: &Start) -> Result<(), String> {
    let text = |path: &Path| {
        path.to_str()
            .map(str::to_string)
            .ok_or_else(|| format!("{} is not valid UTF-8", path.display()))
    };
    let (dir_text, location_text) = (text(dir)?, text(location)?);
    let session = session_name(dir, start.diff.map(Diff::name));
    let runtime = runtime();
    let shown = runtime.join(format!("{session}.shows"));
    let account = start.account.name();
    let shown_text = match start.diff {
        Some(diff) => text(&diff.location)?,
        None => location_text.clone(),
    };
    let shows = format!("{dir_text}\n{shown_text}\n{account}\n");
    let state = is_live(&session);
    if state == Some(true) {
        let running = std::fs::read_to_string(&shown).unwrap_or_default();
        if running != shows {
            let mut lines = running.lines();
            return Err(format!(
                "the session {session} is already open on {} with the map {} and the account {}; \
                 end it with: zellij delete-session --force {session}",
                lines.next().unwrap_or("another directory"),
                lines.next().unwrap_or("?"),
                lines.next().unwrap_or("?"),
            ));
        }
    } else {
        if state == Some(false) {
            zellij(&["delete-session", &session])?;
        }
        let program = std::env::current_exe().map_err(|e| format!("own path: {e}"))?;
        let file = runtime.join(format!("{session}.kdl"));
        let failed = |e: std::io::Error| format!("{}: {e}", runtime.display());
        std::fs::create_dir_all(&runtime).map_err(failed)?;
        let rendered = layout(&text(&program)?, &dir_text, &location_text, start);
        std::fs::write(&file, rendered).map_err(failed)?;
        std::fs::write(&shown, shows).map_err(failed)?;
        let made = detached(&[
            "attach",
            "--create-background",
            &session,
            "options",
            "--default-layout",
            &text(&file)?,
        ])
        .output()
        .map_err(|e| format!("zellij: {e}"))?;
        if !made.status.success() {
            let error = String::from_utf8_lossy(&made.stderr);
            return Err(format!("zellij: {}", error.trim()));
        }
    }
    match std::env::var("ZELLIJ_SESSION_NAME") {
        Ok(current) if current == session => Err(format!("already in the session {session}")),
        Ok(_) => zellij(&["action", "switch-session", &session]).map(|_| ()),
        Err(_) => {
            let error = detached(&["attach", &session]).exec();
            Err(format!("zellij: {error}"))
        }
    }
}

fn panes() -> Result<Vec<Value>, String> {
    if std::env::var_os("ZELLIJ_PANE_ID").is_none() {
        return Err("not inside a zellij session; start it with `hmap <dir> --map <dir>`".into());
    }
    let json = zellij(&["action", "list-panes", "-a", "--json"])?;
    serde_json::from_str(&json).map_err(|e| format!("zellij list-panes: {e}"))
}

fn runs(pane: &Value, program: &str) -> bool {
    [
        "/terminal_command",
        "/pane_command",
        "/command_state/running/command/text",
    ]
    .into_iter()
    .filter_map(|field| pane.pointer(field)?.as_str())
    .filter_map(|command| command.split_whitespace().next())
    .any(|p| Path::new(p).file_name().is_some_and(|name| name == program))
}

fn is_running_terminal(pane: &Value) -> bool {
    pane.get("is_plugin").and_then(Value::as_bool) == Some(false)
        && pane.get("exited").and_then(Value::as_bool) != Some(true)
}

fn pane_id(pane: &Value) -> Option<String> {
    Some(format!("terminal_{}", pane.get("id")?.as_u64()?))
}

fn hx_beside(panes: &[Value], own: u64) -> Option<String> {
    let mut terminals = panes.iter().filter(|p| is_running_terminal(p));
    let tab = terminals
        .clone()
        .find(|p| p.get("id").and_then(Value::as_u64) == Some(own))?
        .get("tab_id")?;
    let hx = terminals.find(|p| p.get("tab_id") == Some(tab) && runs(p, "hx"))?;
    pane_id(hx)
}

/// Opens `place` in the hx pane of this pane's tab and focuses it, or in a new pane to
/// the right when the tab has none.
pub fn open_in_hx(place: &Place) -> Result<(), String> {
    let panes = panes()?;
    let own = std::env::var("ZELLIJ_PANE_ID")
        .ok()
        .and_then(|id| id.parse().ok())
        .ok_or("ZELLIJ_PANE_ID is not a pane number")?;
    let position = format!("{}:{}:{}", place.path.display(), place.line, place.column);
    let Some(hx) = hx_beside(&panes, own) else {
        zellij(&[
            "action",
            "new-pane",
            "--direction",
            "right",
            "--close-on-exit",
            "--name",
            "hx",
            "--",
            "hx",
            &position,
        ])?;
        return Ok(());
    };
    zellij(&["action", "write", "-p", &hx, ESCAPE])?;
    std::thread::sleep(SETTLE);
    let command = format!(":open {}", quoted_argument(&position));
    zellij(&["action", "write-chars", "-p", &hx, &command])?;
    zellij(&["action", "write", "-p", &hx, ENTER])?;
    zellij(&["action", "focus-pane-id", &hx])?;
    Ok(())
}

/// Runs the command line `words` in `dir` in a floating pane that closes when it ends.
pub fn open_floating(name: &str, words: &[String], dir: &Path) -> Result<(), String> {
    if std::env::var_os("ZELLIJ_PANE_ID").is_none() {
        return Err("not inside a zellij session".to_string());
    }
    let dir = dir.display().to_string();
    let mut args = vec!["action", "new-pane", "--floating", "--close-on-exit"];
    args.extend(["--name", name, "--cwd", &dir]);
    args.extend([
        "--width", "90%", "--height", "90%", "-x", "5%", "-y", "5%", "--",
    ]);
    args.extend(words.iter().map(String::as_str));
    zellij(&args).map(|_| ())
}

fn quoted_argument(text: &str) -> String {
    if text.contains(char::is_whitespace) {
        format!("'{}'", text.replace('\'', "''"))
    } else {
        text.to_string()
    }
}

/// Sends `message` to the session's agent as a prompt. A busy agent takes it up after
/// its current turn, and a prompt half typed there is kept.
pub fn ask_agent(message: &str) -> Result<(), String> {
    let panes = panes()?;
    let claude = panes
        .iter()
        .filter(|p| {
            is_running_terminal(p) && ["chobby", "claude", "vibe"].iter().any(|c| runs(p, c))
        })
        .find_map(pane_id)
        .ok_or("this session has no running agent pane")?;
    zellij(&["action", "write", "-p", &claude, CTRL_S])?;
    std::thread::sleep(SETTLE);
    zellij(&["action", "paste", "-p", &claude, message])?;
    std::thread::sleep(SETTLE);
    zellij(&["action", "write", "-p", &claude, ENTER])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_running_hx_of_the_same_tab_is_used() {
        let pane = |id: u64, tab: u64, command: &str, exited: bool| {
            serde_json::json!({"id": id, "is_plugin": false, "tab_id": tab,
                "exited": exited, "pane_command": command})
        };
        let map = pane(0, 0, "hmap view", false);
        let elsewhere = pane(1, 1, "hx /a", false);
        let exited = pane(2, 0, "hx /a", true);
        let beside = pane(3, 0, "/home/u/.cargo/bin/hx /a", false);
        let mut panes = vec![map, elsewhere, exited];
        assert_eq!(hx_beside(&panes, 0), None);
        panes.push(beside);
        assert_eq!(hx_beside(&panes, 0), Some("terminal_3".to_string()));
    }

    #[test]
    fn the_work_account_does_not_inherit_the_hobby_one() {
        let claude = |account, prompt| Start {
            account,
            guide: "g",
            prompt,
            diff: None,
        };
        let work = layout(
            "hmap",
            "/d",
            "/m",
            &claude(Account::Work, Some("a \"b\"\nc")),
        );
        assert!(work.contains("command=\"env\""));
        assert!(work.contains(
            r#"args "-u" "CLAUDE_CONFIG_DIR" "claude" "--add-dir" "/m" "--append-system-prompt" "g" "a \"b\"\nc""#
        ));
        let hobby = layout("hmap", "/d", "/m", &claude(Account::Hobby, None));
        assert!(hobby.contains("command=\"chobby\""));
        assert!(hobby.contains(r#"args "--add-dir" "/m" "--append-system-prompt" "g""#));
    }

    #[test]
    fn vibe_gets_the_guide_in_front_of_its_first_prompt() {
        let start = |prompt| Start {
            account: Account::Vibe,
            guide: "g",
            prompt,
            diff: None,
        };
        let asked = layout("hmap", "/d", "/m", &start(Some("p")));
        assert!(asked.contains("tab name=\"vibe\""));
        assert!(asked.contains("command=\"vibe\""));
        assert!(asked.contains(r#"args "--add-dir" "/m" "g\n\np""#));
        let idle = layout("hmap", "/d", "/m", &start(None));
        assert!(idle.contains(r#"args "--add-dir" "/m" "g""#));
    }

    #[test]
    fn a_session_name_is_short_and_has_no_special_characters() {
        assert_eq!(
            session_name(Path::new("/a/my repo.rs"), None),
            "hmap-my-repo-rs"
        );
        let long = format!("/a/{}", "x".repeat(90));
        assert_eq!(session_name(Path::new(&long), None).len(), 5 + LONGEST_NAME);
        let names = ["a", "b"].map(|d| session_name(Path::new(&long), Some(d)));
        assert!(names.iter().all(|n| n.len() == 5 + LONGEST_NAME) && names[0] != names[1]);
        assert_eq!(
            session_name(Path::new("/a/city"), Some("x@y")),
            "hmap-city-x-y"
        );
    }
}
