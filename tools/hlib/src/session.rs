//! The zellij session the library lives in, apart from every `hcdev` session, and the
//! one hx pane in it that cards are opened in.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The session's name, and the name of the installed layout that starts `hlib tui`.
pub const SESSION: &str = "hlib";

const ESCAPE_GAP: std::time::Duration = std::time::Duration::from_millis(100);

fn zellij() -> Command {
    Command::new("zellij")
}

fn session_state() -> Option<bool> {
    let out = zellij()
        .args(["list-sessions", "--no-formatting"])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find(|l| l.starts_with(&format!("{SESSION} ")))
        .map(|l| !l.contains("EXITED"))
}

fn run(cmd: &mut Command) -> Result<String, String> {
    let out = cmd.output().map_err(|e| format!("zellij: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(format!(
            "zellij: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// Puts this terminal in the library session, creating it when absent: from inside
/// another zellij session it switches the client over, anywhere else it replaces this
/// process with an attached client. Returns only on error, or when already there.
pub fn enter() -> Result<(), String> {
    let current = std::env::var("ZELLIJ_SESSION_NAME").ok();
    if current.as_deref() == Some(SESSION) {
        return Err(format!("already in the {SESSION} session"));
    }
    let state = session_state();
    if state == Some(false) {
        run(zellij().args(["delete-session", SESSION]))?;
    }
    let live = state == Some(true);
    if current.is_some() {
        if !live {
            run(zellij()
                .args([
                    "attach",
                    "--create-background",
                    SESSION,
                    "options",
                    "--default-layout",
                    SESSION,
                ])
                .env_remove("ZELLIJ")
                .env_remove("ZELLIJ_SESSION_NAME")
                .env_remove("ZELLIJ_PANE_ID"))?;
        }
        run(zellij().args(["action", "switch-session", SESSION]))?;
        return Ok(());
    }
    let err = if live {
        zellij().args(["attach", SESSION]).exec()
    } else {
        zellij()
            .args(["--session", SESSION, "--new-session-with-layout", SESSION])
            .exec()
    };
    Err(format!("zellij: {err}"))
}

fn pane_file() -> PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    runtime.join(SESSION).join("hx-pane")
}

enum Pane {
    Running,
    Exited,
    Gone,
}

fn pane_state(id: &str) -> Pane {
    let Some(number) = id
        .strip_prefix("terminal_")
        .and_then(|n| n.parse::<u64>().ok())
    else {
        return Pane::Gone;
    };
    let Ok(json) = run(zellij().args(["action", "list-panes", "-a", "--json"])) else {
        return Pane::Gone;
    };
    hx_pane_state(&json, number)
}

fn hx_pane_state(list_panes_json: &str, number: u64) -> Pane {
    let panes: Vec<serde_json::Value> = serde_json::from_str(list_panes_json).unwrap_or_default();
    let pane = panes
        .iter()
        .find(|p| p["is_plugin"].as_bool() == Some(false) && p["id"].as_u64() == Some(number))
        .filter(|p| runs_hx(p));
    match pane {
        Some(p) if p["exited"].as_bool() == Some(true) => Pane::Exited,
        Some(_) => Pane::Running,
        None => Pane::Gone,
    }
}

fn runs_hx(pane: &serde_json::Value) -> bool {
    [
        "/terminal_command",
        "/pane_command",
        "/command_state/running/command/text",
    ]
    .into_iter()
    .filter_map(|field| pane.pointer(field)?.as_str())
    .filter_map(|command| command.split_whitespace().next())
    .any(|program| {
        Path::new(program)
            .file_name()
            .is_some_and(|name| name == "hx")
    })
}

/// Opens `path` in the session's hx pane and focuses it: the pane opened by an earlier
/// call when it still runs hx, else a new one to the right. Must run inside the session.
pub fn open_in_hx(path: &Path) -> Result<(), String> {
    let file = pane_file();
    let stored = std::fs::read_to_string(&file)
        .ok()
        .map(|s| s.trim().to_string());
    if let Some(id) = stored {
        match pane_state(&id) {
            Pane::Running => {
                run(zellij().args(["action", "write-chars", "-p", &id, "\x1b"]))?;
                std::thread::sleep(ESCAPE_GAP);
                let command = format!(":open {}\r", path.display());
                run(zellij().args(["action", "write-chars", "-p", &id, &command]))?;
                run(zellij().args(["action", "focus-pane-id", &id]))?;
                return Ok(());
            }
            Pane::Exited => {
                let _ = run(zellij().args(["action", "close-pane", "-p", &id]));
            }
            Pane::Gone => {}
        }
    }
    let id = run(zellij()
        .args(["action", "new-pane", "--direction", "right", "--", "hx"])
        .arg(path))?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&file, &id).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(json: &str) -> &'static str {
        match hx_pane_state(json, 1) {
            Pane::Running => "running",
            Pane::Exited => "exited",
            Pane::Gone => "gone",
        }
    }

    #[test]
    fn hx_pane_is_found_by_terminal_command_in_a_headless_session() {
        let json = r#"[{"id":1,"is_plugin":false,"exited":false,"terminal_command":"hx /a.md"}]"#;
        assert_eq!(state(json), "running");
    }

    #[test]
    fn hx_pane_is_found_by_pane_command_when_a_client_is_attached() {
        let json = r#"[{"id":1,"is_plugin":false,"exited":false,"terminal_command":null,
            "pane_command":"/home/u/.cargo/bin/hx /a.md",
            "command_state":{"running":{"command":{"text":"hx /a.md"}}}}]"#;
        assert_eq!(state(json), "running");
    }

    #[test]
    fn exited_hx_pane_is_reported_exited() {
        let json = r#"[{"id":1,"is_plugin":false,"exited":true,"terminal_command":null,
            "pane_command":"/usr/bin/hx /a.md"}]"#;
        assert_eq!(state(json), "exited");
    }

    #[test]
    fn pane_running_another_program_is_gone() {
        let json = r#"[{"id":1,"is_plugin":false,"exited":false,"terminal_command":null,
            "pane_command":"/usr/bin/hxd /a.md"}]"#;
        assert_eq!(state(json), "gone");
    }

    #[test]
    fn plugin_with_the_same_id_is_gone() {
        let json = r#"[{"id":1,"is_plugin":true,"exited":false,"terminal_command":"hx"}]"#;
        assert_eq!(state(json), "gone");
    }
}
