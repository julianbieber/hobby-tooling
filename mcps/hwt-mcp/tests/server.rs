//! The server as an agent meets it: over stdio, against a scratch home directory.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        for dir in [
            ".config",
            "bin",
            "run",
            "fun_repos/p",
            "fun_repos/hobby-mimisbrunnr/notes",
        ] {
            fs::create_dir_all(home.path(dir)).unwrap();
        }
        symlink(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dotfiles/nushell"),
            home.path(".config/nushell"),
        )
        .unwrap();
        home.git("fun_repos/p", &["init", "-q", "-b", "main"]);
        home.git("fun_repos/p", &["commit", "-q", "--allow-empty", "-m", "x"]);
        home
    }

    fn path(&self, rest: &str) -> PathBuf {
        self.0.path().join(rest)
    }

    fn git(&self, dir: &str, args: &[&str]) {
        let done = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.test"])
            .args(args)
            .current_dir(self.path(dir))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .status()
            .unwrap();
        assert!(done.success());
    }

    fn task(&self, project: &str, topic: &str, task: &str) {
        let notes = self.path(&format!(
            "fun_repos/hobby-mimisbrunnr/notes/{project}/{topic}/{task}"
        ));
        fs::create_dir_all(&notes).unwrap();
        fs::write(notes.join("task.json"), r#"{"done":false,"blocked":null}"#).unwrap();
    }

    fn checked_out(&self, topic: &str, task: &str) -> String {
        self.task("p", topic, task);
        let dir = format!("fun_worktrees/p/{topic}/{task}");
        let full = self.path(&dir);
        self.git(
            "fun_repos/p",
            &["worktree", "add", "-q", "-b", task, full.to_str().unwrap()],
        );
        dir
    }

    fn stub(&self, name: &str, script: &str) {
        let file = self.path("bin").join(name);
        fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn server(&self, dir: &str) -> Server {
        let path = format!(
            "{}:{}",
            self.path("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let mut child = Command::new(env!("CARGO_BIN_EXE_hobby-hwt-mcp"))
            .current_dir(self.path(dir))
            .env("HOME", self.0.path())
            .env("XDG_CONFIG_HOME", self.path(".config"))
            .env("XDG_RUNTIME_DIR", self.path("run"))
            .env("ZELLIJ_SOCKET_DIR", self.path("run"))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("CLAUDECODE", "1")
            .env("PATH", path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut server = Server {
            stdin: child.stdin.take().unwrap(),
            stdout: BufReader::new(child.stdout.take().unwrap()),
            child,
            last: 0,
        };
        server.request(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {},
                   "clientInfo": {"name": "test", "version": "0"}}),
        );
        server.write(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        server
    }
}

struct Server {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    last: u64,
}

impl Server {
    fn write(&mut self, message: &Value) {
        writeln!(self.stdin, "{message}").unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.last += 1;
        let id = self.last;
        self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            assert_ne!(self.stdout.read_line(&mut line).unwrap(), 0);
            let message: Value = serde_json::from_str(&line).unwrap();
            if message["id"] == json!(id) {
                return message["result"].clone();
            }
        }
    }

    fn call(&mut self, tool: &str, args: Value) -> Result<Value, String> {
        let reply = self.request("tools/call", json!({"name": tool, "arguments": args}));
        let text = reply["content"][0]["text"].as_str().unwrap().to_owned();
        if reply["isError"] == json!(true) {
            Err(text)
        } else {
            Ok(serde_json::from_str(&text).unwrap())
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

#[test]
fn commands_left_to_the_user_have_no_tool() {
    let home = Home::new();
    let tools = home.server(".").request("tools/list", json!({}));
    let tools = tools["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 26);
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        for word in ["forget", "sweep", "sync", "refresh", "prune", "sessions"] {
            assert!(!name.contains(word), "{name}");
        }
        assert!(tool["inputSchema"]["properties"].get("force").is_none());
    }
}

#[test]
fn a_session_is_told_its_own_task() {
    let home = Home::new();
    let dir = home.checked_out("t", "alpha");
    let here = home.server(&dir).call("task_here", json!({})).unwrap();
    assert_eq!(here["result"]["task"], "alpha");
    assert_eq!(here["result"]["base"], "main");
    assert_eq!(here["messages"], json!([]));
}

#[test]
fn a_new_task_is_checked_out_and_listed() {
    let home = Home::new();
    let mut server = home.server("fun_repos/p");
    let made = server
        .call("task_new", json!({"task": "beta", "topic": "t"}))
        .unwrap();
    let worktree = home.path("fun_worktrees/p/t/beta");
    assert_eq!(made["result"], json!(worktree));
    assert!(worktree.join(".git").exists());
    let listed = server.call("task_list", json!({})).unwrap();
    assert_eq!(listed["result"][0]["task"], "beta");
    let done = server.call("task_list", json!({"state": "done"})).unwrap();
    assert_eq!(done["result"], json!([]));
}

#[test]
fn a_task_is_only_found_by_its_exact_name() {
    let home = Home::new();
    home.task("p", "t", "wind-field");
    let refused = home
        .server(".")
        .call("task_block", json!({"task": "wind", "reason": "x"}))
        .unwrap_err();
    assert!(refused.contains("p/t/wind-field"), "{refused}");
    assert!(!refused.contains("nu::shell"), "{refused}");
}

#[test]
fn a_name_two_projects_share_needs_the_project() {
    let home = Home::new();
    home.task("p", "t", "same");
    home.task("q", "t", "same");
    let mut server = home.server(".");
    let refused = server
        .call("task_block", json!({"task": "same"}))
        .unwrap_err();
    assert!(refused.contains("p/t/same, q/t/same"), "{refused}");
    server
        .call(
            "task_block",
            json!({"task": "same", "project": "q", "reason": "later"}),
        )
        .unwrap();
    let blocked = server
        .call("task_list", json!({"state": "blocked"}))
        .unwrap();
    assert_eq!(blocked["result"].as_array().unwrap().len(), 1);
    assert_eq!(blocked["result"][0]["reason"], "later");
    server
        .call("task_unblock", json!({"task": "same", "project": "q"}))
        .unwrap();
    let blocked = server
        .call("task_list", json!({"state": "blocked"}))
        .unwrap();
    assert_eq!(blocked["result"], json!([]));
}

#[test]
fn done_is_refused_without_a_pull_request_unless_dropped() {
    let home = Home::new();
    let dir = home.checked_out("t", "alpha");
    let mut server = home.server(&dir);
    let refused = server.call("task_done", json!({})).unwrap_err();
    assert!(refused.contains("no pull request"), "{refused}");
    server.call("task_done", json!({"dropped": true})).unwrap();
    let done = server.call("task_list", json!({"state": "done"})).unwrap();
    assert_eq!(done["result"][0]["task"], "alpha");
    server.call("task_undone", json!({})).unwrap();
}

#[test]
fn an_aspect_goes_from_added_to_checked_out_to_closed() {
    let home = Home::new();
    let dir = home.checked_out("t", "alpha");
    let mut server = home.server(&dir);
    for (name, after) in [("one", json!([])), ("two", json!(["one"]))] {
        server
            .call(
                "aspect_new",
                json!({"name": name, "goal": "it's \"$quoted\"; (ls)", "kind": "code", "after": after}),
            )
            .unwrap();
    }
    let started = server.call("aspect_start", json!({"name": "two"})).unwrap();
    let worktree = home.path("fun_aspects/p/t/alpha/two");
    assert_eq!(started["result"], json!(worktree));
    assert!(
        started["messages"]
            .to_string()
            .contains("No tab was opened")
    );
    let listed = server.call("aspect_list", json!({})).unwrap();
    let two = &listed["result"][1];
    assert_eq!(two["after"], json!(["one"]));
    assert_eq!(two["goal"], "it's \"$quoted\"; (ls)");
    assert_eq!(two["present"], true);
    fs::write(worktree.join("scratch"), "x").unwrap();
    let refused = server
        .call("aspect_close", json!({"name": "two"}))
        .unwrap_err();
    assert!(refused.contains("untracked"), "{refused}");
    fs::remove_file(worktree.join("scratch")).unwrap();
    server.call("aspect_close", json!({"name": "two"})).unwrap();
    assert!(!worktree.exists());
}

#[test]
fn an_aspect_of_a_session_without_a_window_opens_no_tab() {
    let home = Home::new();
    let dir = home.checked_out("t", "alpha");
    home.stub(
        "zellij",
        "case \"$*\" in list-sessions*) echo 'hcdev-p-t-alpha [Created 1s ago]';; *list-clients) echo CLIENT_ID;; *) echo \"$*\" >> \"$HOME/calls\";; esac",
    );
    let mut server = home.server(&dir);
    server
        .call(
            "aspect_new",
            json!({"name": "one", "goal": "g", "kind": "research"}),
        )
        .unwrap();
    let started = server.call("aspect_start", json!({"name": "one"})).unwrap();
    assert!(started["messages"].to_string().contains("without a window"));
    assert!(!home.path("calls").exists());
}

#[test]
fn a_stage_is_recorded_for_the_session_s_own_work() {
    let home = Home::new();
    let dir = home.checked_out("t", "alpha");
    let mut server = home.server(&dir);
    server
        .call(
            "aspect_stage",
            json!({"stage": "frame", "waiting_on": "an answer"}),
        )
        .unwrap();
    let record = home.path("fun_repos/hobby-mimisbrunnr/notes/p/t/alpha/build-task.json");
    let record: Value = serde_json::from_str(&fs::read_to_string(record).unwrap()).unwrap();
    assert_eq!(record["phase"], "frame");
    assert_eq!(record["waiting_on"], "an answer");
}

#[test]
fn a_worktree_is_removed_and_restored_but_never_the_session_s_own() {
    let home = Home::new();
    let dir = home.checked_out("t", "alpha");
    let beta = home.path(&home.checked_out("t", "beta"));
    let mut server = home.server(&dir);
    for tool in ["task_remove", "session_close"] {
        let refused = server.call(tool, json!({"task": "alpha"})).unwrap_err();
        assert!(refused.contains("this session works on"), "{refused}");
    }
    fs::write(beta.join("scratch"), "x").unwrap();
    let refused = server
        .call("task_remove", json!({"task": "beta"}))
        .unwrap_err();
    assert!(refused.contains("untracked"), "{refused}");
    fs::remove_file(beta.join("scratch")).unwrap();
    server.call("task_remove", json!({"task": "beta"})).unwrap();
    assert!(!beta.exists());
    server
        .call("task_restore", json!({"task": "beta"}))
        .unwrap();
    assert!(beta.exists());
}

#[test]
fn a_session_opens_in_a_window_that_knows_nothing_of_the_caller() {
    let home = Home::new();
    let dir = home.checked_out("t", "alpha");
    home.stub(
        "alacritty",
        "{ echo \"$@\"; env; } > \"$HOME/window.tmp\"; mv \"$HOME/window.tmp\" \"$HOME/window\"",
    );
    home.stub("zellij", "exit 1");
    let opened = home
        .server(&dir)
        .call("session_open", json!({"task": "alpha", "agent": "vibe"}))
        .unwrap();
    assert_eq!(opened["result"], "hcdev-p-t-alpha");
    let window = home.path("window");
    for _ in 0..100 {
        if window.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let window = fs::read_to_string(window).unwrap();
    assert!(window.contains("hcdev wt $o.task"), "{window}");
    assert!(window.contains(r#""agent":"vibe""#), "{window}");
    for gone in ["CLAUDECODE=", "HOBBY_HWT_MCP_ARGS=", "ZELLIJ_PANE_ID="] {
        assert!(!window.contains(gone), "{gone}");
    }
}

#[test]
fn a_program_s_refusal_is_the_error() {
    let home = Home::new();
    home.stub("happ", "echo 4711");
    home.stub(
        "hrun",
        "echo 'mise WARN x' >&2; echo 'hrun: no pane' >&2; exit 1",
    );
    let mut server = home.server(".");
    let started = server
        .call("app_start", json!({"dir": "/x", "command": "true"}))
        .unwrap();
    assert_eq!(started["result"], "4711");
    let refused = server
        .call("run_pane_send", json!({"command": "ls"}))
        .unwrap_err();
    assert_eq!(refused, "hrun: no pane");
}
