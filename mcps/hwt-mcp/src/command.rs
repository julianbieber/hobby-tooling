//! Running the task tooling in a session's directory and telling its result apart from what
//! it printed on the way.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::parent_id;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

const ARGS: &str = "HOBBY_HWT_MCP_ARGS";
const MARK: char = '\u{1e}';
const PRELUDE: &str = include_str!("prelude.nu");

#[derive(Debug, Error)]
pub enum CommandError {
    #[error("neither XDG_CONFIG_HOME nor HOME is set, so hwt.nu cannot be found")]
    NoHome,
    #[error("cannot start `{program}`: {source}")]
    Start {
        program: String,
        source: std::io::Error,
    },
    /// The command ran and refused or failed; the text is its own message.
    #[error("{0}")]
    Failed(String),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Reply {
    pub result: Value,
    pub messages: Vec<String>,
}

#[derive(Deserialize)]
struct Outcome {
    #[serde(default)]
    result: Value,
    error: Option<String>,
}

/// Runs commands in one directory, with the environment of the agent that started the server.
#[derive(Debug, Clone)]
pub struct Runner {
    dir: PathBuf,
    modules: PathBuf,
    env: BTreeMap<OsString, OsString>,
}

impl Runner {
    /// `modules` is the directory that holds `hwt.nu` and `hcdev.nu`. `env` is the whole
    /// environment commands get; what marks a process as part of a Claude session is dropped.
    pub fn new(
        dir: PathBuf,
        modules: PathBuf,
        env: impl IntoIterator<Item = (OsString, OsString)>,
    ) -> Self {
        let env = env
            .into_iter()
            .filter(|(name, _)| !marks_claude(name))
            .collect();
        Self { dir, modules, env }
    }

    /// For the current directory and the installed modules. Variables the agent has but did
    /// not hand to the server are taken from the agent's process.
    pub fn from_env() -> Result<Self, CommandError> {
        let mut env = environment_of(parent_id());
        env.extend(std::env::vars_os());
        let modules = env
            .get(OsStr::new("XDG_CONFIG_HOME"))
            .map(PathBuf::from)
            .or_else(|| {
                env.get(OsStr::new("HOME"))
                    .map(|h| Path::new(h).join(".config"))
            })
            .ok_or(CommandError::NoHome)?
            .join("nushell");
        let dir = std::env::current_dir().map_err(|source| CommandError::Start {
            program: "nu".to_owned(),
            source,
        })?;
        Ok(Self::new(dir, modules, env))
    }

    /// Evaluates `body` with the `hwt` and `hcdev` commands in scope and `args` as `$a`.
    pub fn nu(&self, body: &str, args: &impl Serialize) -> Result<Reply, CommandError> {
        let hwt = serde_json::to_string(&self.modules.join("hwt.nu"))?;
        let hcdev = serde_json::to_string(&self.modules.join("hcdev.nu"))?;
        let script = format!(
            "use {hwt} *\nuse {hcdev} *\n{PRELUDE}\n\
             let a = ($env.{ARGS} | from json)\nhide-env {ARGS}\n\
             let out = (try {{ {{result: (do {{ {body} }})}} }} catch {{|e| {{error: $e.msg}} }})\n\
             print $\"(char -u '1e')($out | to json --raw)\"\n"
        );
        let mut command = self.command("nu");
        command
            .args(["-n", "-c", &script])
            .env(ARGS, serde_json::to_string(args)?);
        let output = output(command, "nu")?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let Some((printed, outcome)) = stdout.rsplit_once(MARK) else {
            return Err(CommandError::Failed(complaint(&output)));
        };
        let outcome: Outcome = serde_json::from_str(outcome)?;
        match outcome.error {
            Some(message) if message.starts_with("External command") => {
                let said = lines(&String::from_utf8_lossy(&output.stderr)).join("\n");
                Err(CommandError::Failed(if said.is_empty() {
                    message
                } else {
                    said
                }))
            }
            Some(message) => Err(CommandError::Failed(message)),
            None => Ok(Reply {
                result: outcome.result,
                messages: lines(printed),
            }),
        }
    }

    /// Runs a program; what it prints is the result.
    pub fn program(&self, program: &str, args: &[&str]) -> Result<Reply, CommandError> {
        let mut command = self.command(program);
        command.args(args);
        let output = output(command, program)?;
        if !output.status.success() {
            return Err(CommandError::Failed(complaint(&output)));
        }
        let said = lines(&String::from_utf8_lossy(&output.stdout)).join("\n");
        Ok(Reply {
            result: if said.is_empty() {
                Value::Null
            } else {
                Value::String(said)
            },
            messages: Vec::new(),
        })
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(&self.dir)
            .env_clear()
            .envs(&self.env)
            .env("PWD", &self.dir)
            .stdin(Stdio::null());
        command
    }
}

fn output(mut command: Command, program: &str) -> Result<Output, CommandError> {
    command.output().map_err(|source| CommandError::Start {
        program: program.to_owned(),
        source,
    })
}

fn marks_claude(name: &OsStr) -> bool {
    let name = name.as_bytes();
    name == b"CLAUDECODE" || name == b"CLAUDE_PROJECT_DIR" || name.starts_with(b"CLAUDE_CODE_")
}

fn environment_of(pid: u32) -> BTreeMap<OsString, OsString> {
    std::fs::read(format!("/proc/{pid}/environ"))
        .unwrap_or_default()
        .split(|b| *b == 0)
        .filter_map(|entry| {
            let at = entry.iter().position(|b| *b == b'=')?;
            let (name, value) = entry.split_at_checked(at)?;
            Some((
                OsStr::from_bytes(name).to_owned(),
                OsStr::from_bytes(value.strip_prefix(b"=")?).to_owned(),
            ))
        })
        .collect()
}

fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty() && !l.starts_with("mise "))
        .map(str::to_owned)
        .collect()
}

fn complaint(output: &Output) -> String {
    let said = lines(&String::from_utf8_lossy(&output.stderr)).join("\n");
    if said.is_empty() {
        format!("failed with {}", output.status)
    } else {
        said
    }
}
