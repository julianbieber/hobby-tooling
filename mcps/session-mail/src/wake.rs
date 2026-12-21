//! Reaching a running session: whether it can be woken now, and waking it by typing a
//! prompt into its zellij pane.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

use crate::layout::{Layout, Seat, TaskId};
use crate::mail::{ALL, Message};

const CALL_TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(20);

/// What became of a stored message for one recipient.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// Its turn had ended; a prompt was typed into its pane.
    Woken,
    /// It is mid-turn and gets the mail when the turn ends.
    Busy,
    /// It waits on the user, and gets the mail at its next prompt or turn end.
    WaitsOnUser,
    /// Its prompt holds a draft, or cannot be read while the user has the pane focused; it
    /// gets the mail at its next prompt.
    Drafting,
    /// It gets the mail when it starts.
    NotRunning,
}

impl Delivery {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Woken => "woken",
            Self::Busy => "busy",
            Self::WaitsOnUser => "waits_on_user",
            Self::Drafting => "drafting",
            Self::NotRunning => "not_running",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub to: String,
    pub delivery: Delivery,
}

/// The running sessions, as the session-state hook records them.
#[derive(Debug, Clone)]
pub struct Sessions {
    dir: PathBuf,
}

struct Pane {
    session: String,
    pane: String,
    busy: bool,
}

impl Sessions {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn pane_of(&self, layout: &Layout, seat: &Seat) -> Option<Pane> {
        fs::read_dir(&self.dir)
            .ok()?
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| serde_json::from_str(&fs::read_to_string(e.path()).ok()?).ok())
            .filter(|r: &Value| {
                r.get("project_dir")
                    .and_then(Value::as_str)
                    .and_then(|d| layout.seat_of(Path::new(d)))
                    .as_ref()
                    == Some(seat)
                    && alive(r)
            })
            .filter_map(|r| {
                let text = |key: &str| {
                    r.get(key)
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                };
                let pane = Pane {
                    session: text("zellij_session")?,
                    pane: text("zellij_pane")?,
                    busy: text("state").as_deref() == Some("busy"),
                };
                Some((r.get("since").and_then(Value::as_u64).unwrap_or(0), pane))
            })
            .max_by_key(|(since, _)| *since)
            .map(|(_, pane)| pane)
    }

    /// Wakes each recipient of a stored message that can be woken now, and says for every
    /// one what happened.
    pub fn wake(&self, layout: &Layout, id: &TaskId, message: &Message) -> Vec<Report> {
        let names = if message.to == ALL {
            let mut names = layout.names(id);
            names.retain(|n| *n != message.from);
            names
        } else {
            vec![message.to.clone()]
        };
        names
            .into_iter()
            .map(|to| {
                let seat = Seat {
                    task: id.clone(),
                    name: to.clone(),
                };
                let delivery = self
                    .pane_of(layout, &seat)
                    .map_or(Delivery::NotRunning, |pane| reach(&pane, message));
                Report { to, delivery }
            })
            .collect()
    }
}

fn alive(record: &Value) -> bool {
    match record.get("pid").and_then(Value::as_u64) {
        Some(pid) if pid > 0 => Path::new("/proc").join(pid.to_string()).exists(),
        _ => true,
    }
}

fn reach(pane: &Pane, message: &Message) -> Delivery {
    let Some(status) = zellij(&pane.session, &["list-panes", "--json"])
        .and_then(|json| pane_status(&json, &pane.pane))
    else {
        return Delivery::NotRunning;
    };
    match status.as_str() {
        "NeedsYou" => Delivery::WaitsOnUser,
        "Done" | "Idle" if !pane.busy => {
            if !may_type(pane) {
                Delivery::Drafting
            } else if type_prompt(pane, message) {
                Delivery::Woken
            } else {
                Delivery::NotRunning
            }
        }
        _ => Delivery::Busy,
    }
}

fn may_type(pane: &Pane) -> bool {
    let target = format!("terminal_{}", pane.pane);
    let dump = ["dump-screen", "--ansi", "--pane-id", &target];
    zellij(&pane.session, &dump)
        .and_then(|screen| prompt_is_empty(&screen))
        .unwrap_or_else(|| {
            zellij(&pane.session, &["list-clients"])
                .is_some_and(|clients| !watched(&clients, &pane.pane))
        })
}

struct Cell {
    ch: char,
    dim: bool,
    inverse: bool,
}

fn cells(line: &str) -> Vec<Cell> {
    let (mut dim, mut inverse) = (false, false);
    let mut out = Vec::new();
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        if ch != '\u{1b}' {
            out.push(Cell { ch, dim, inverse });
            continue;
        }
        let code: String = chars.by_ref().take_while(|c| *c != 'm').collect();
        match code.trim_start_matches('[') {
            "" | "0" => (dim, inverse) = (false, false),
            "2" => dim = true,
            "22" => dim = false,
            "7" => inverse = true,
            "27" => inverse = false,
            _ => {}
        }
    }
    out
}

fn prompt_is_empty(screen: &str) -> Option<bool> {
    let lines: Vec<Vec<Cell>> = screen.lines().map(cells).collect();
    let is_rule = |line: &[Cell]| {
        line.iter()
            .find(|c| !c.ch.is_whitespace())
            .is_some_and(|c| c.ch == '─')
    };
    let input = lines.windows(3).rev().find_map(|w| match w {
        [above, input, _] if is_rule(above) => {
            let text: Vec<&Cell> = input.iter().filter(|c| !c.ch.is_whitespace()).collect();
            matches!(text.first()?.ch, '❯' | '>').then_some((text, w))
        }
        _ => None,
    })?;
    let (text, window) = input;
    let one_line = window.last().is_some_and(|below| is_rule(below));
    let typed = text.get(1..).unwrap_or_default();
    let placeholder = match typed {
        [cursor, rest @ ..] if cursor.inverse && !rest.is_empty() => rest,
        all => all,
    };
    Some(one_line && placeholder.iter().all(|c| c.dim))
}

fn type_prompt(pane: &Pane, message: &Message) -> bool {
    let text = format!(
        "Session mail #{} from {}. It comes with this prompt; if you do not see it, call mail_inbox.",
        message.seq, message.from
    );
    let target = format!("terminal_{}", pane.pane);
    zellij(&pane.session, &["write-chars", "--pane-id", &target, &text]).is_some()
        && zellij(&pane.session, &["send-keys", "--pane-id", &target, "Enter"]).is_some()
}

fn zellij(session: &str, args: &[&str]) -> Option<String> {
    run(
        Command::new("zellij")
            .args(["--session", session, "action"])
            .args(args),
        CALL_TIMEOUT,
    )
}

fn pane_status(panes_json: &str, pane: &str) -> Option<String> {
    let panes: Vec<Value> = serde_json::from_str(panes_json).ok()?;
    panes
        .iter()
        .find(|p| {
            p.get("is_plugin") == Some(&Value::Bool(false))
                && p.get("id").map(Value::to_string).as_deref() == Some(pane)
        })?
        .pointer("/attention/status")?
        .as_str()
        .map(str::to_owned)
}

fn watched(clients: &str, pane: &str) -> bool {
    let target = format!("terminal_{pane}");
    clients
        .lines()
        .skip(1)
        .any(|l| l.split_whitespace().nth(1) == Some(target.as_str()))
}

fn run(cmd: &mut Command, timeout: Duration) -> Option<String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        stdout.read_to_string(&mut out).map(|_| out)
    });
    let status = wait_within(&mut child, timeout);
    let out = reader.join().ok()?.ok()?;
    status?.success().then_some(out)
}

fn wait_within(child: &mut Child, timeout: Duration) -> Option<ExitStatus> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PANES: &str = r#"[
        {"id": 0, "is_plugin": true, "attention": {"status": "Done"}},
        {"id": 0, "is_plugin": false, "attention": {"status": "NeedsYou"}},
        {"id": 3, "is_plugin": false, "attention": {"status": "Done"}}
    ]"#;

    #[test]
    fn pane_status_skips_plugins_with_the_same_id() {
        assert_eq!(pane_status(PANES, "0").as_deref(), Some("NeedsYou"));
        assert_eq!(pane_status(PANES, "3").as_deref(), Some("Done"));
        assert_eq!(pane_status(PANES, "9"), None);
        assert_eq!(pane_status("not json", "0"), None);
    }

    #[test]
    fn watched_reads_the_focused_pane_column() {
        let clients = "CLIENT_ID  ZELLIJ_PANE_ID RUNNING_COMMAND\n1          terminal_3     vibe\n";
        assert!(watched(clients, "3"));
        assert!(!watched(clients, "0"));
    }

    fn screen(input: &str, below: &str) -> String {
        format!("reply\n\u{1b}[2m──── auto\u{1b}[22m ─\n{input}\n{below}\nstatus\n")
    }

    #[test]
    fn a_bare_prompt_and_a_placeholder_are_empty() {
        let empty = |input: &str| prompt_is_empty(&screen(input, "────"));
        assert_eq!(empty("\u{1b}[1m>"), Some(true));
        assert_eq!(
            empty("❯\u{a0}\u{1b}[39m\u{1b}[2mTry \"fix it\""),
            Some(true)
        );
        assert_eq!(
            empty("❯\u{a0}\u{1b}[7mT\u{1b}[27m\u{1b}[2mry \"fix it\""),
            Some(true)
        );
    }

    #[test]
    fn a_draft_is_not_empty() {
        let empty = |input: &str, below: &str| prompt_is_empty(&screen(input, below));
        assert_eq!(
            empty("\u{1b}[1m> \u{1b}[mhalf a draft\u{1b}[7m ", "────"),
            Some(false)
        );
        assert_eq!(empty("❯ \u{1b}[7ma", "────"), Some(false));
        assert_eq!(empty("❯ ", "  second line"), Some(false));
    }

    #[test]
    fn a_screen_without_a_prompt_says_nothing() {
        assert_eq!(prompt_is_empty("> a quoted line\ntext\n"), None);
    }

    #[test]
    fn a_command_past_its_deadline_gives_nothing() {
        let out = run(
            Command::new("sh").args(["-c", "head -c 200000 /dev/zero | tr '\\0' x"]),
            Duration::from_secs(5),
        );
        assert_eq!(out.unwrap().len(), 200_000);
        assert!(run(Command::new("sleep").arg("5"), Duration::from_millis(100)).is_none());
    }

    #[test]
    fn the_newest_live_record_in_the_seats_directory_is_its_session() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = Layout::under(Path::new("/h"));
        let record = |file: &str, dir: &str, since: u64, pid: u32, pane: &str| {
            let r = json!({"state": "idle", "since": since, "project_dir": dir, "pid": pid,
                "zellij_session": "s", "zellij_pane": pane});
            fs::write(tmp.path().join(file), r.to_string()).unwrap();
        };
        let me = std::process::id();
        record("a.json", "/h/fun_aspects/p/t/k/api", 1, me, "1");
        record("b.json", "/h/fun_aspects/p/t/k/api/src", 2, me, "2");
        record("c.json", "/h/fun_aspects/p/t/k/api", 3, u32::MAX, "3");
        record("d.json", "/h/fun_worktrees/p/t/k", 4, me, "4");
        let seat = layout
            .seat_of(Path::new("/h/fun_aspects/p/t/k/api"))
            .unwrap();
        let sessions = Sessions::new(tmp.path().to_path_buf());
        assert_eq!(sessions.pane_of(&layout, &seat).unwrap().pane, "2");
    }
}
