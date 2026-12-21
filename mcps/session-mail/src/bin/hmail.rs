//! Session mail from a shell: send and read a task's mail, answer an agent's hook, and get
//! mailed once a command succeeds.

use std::error::Error;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

use clap::{Parser, Subcommand};
use hobby_session_mail::hook::{HookInput, deliver};
use hobby_session_mail::mail::{Kind, MailError, render};
use hobby_session_mail::post::Post;
use hobby_session_mail::watch::Watch;
use serde::Deserialize;
use serde::de::IntoDeserializer;
use serde::de::value::{Error as ValueError, StrDeserializer};

const INTERVAL: Duration = Duration::from_secs(30);

#[derive(Debug, Parser)]
#[command(
    name = "hmail",
    about = "Mail between the agent sessions of the hobby task this directory is in"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Send a message and print what became of it for each recipient
    Send {
        /// An aspect's name, `main`, or `*` for every other session
        to: String,
        /// done, question, answer, turn or fyi
        #[arg(long, value_parser = kind)]
        kind: Kind,
        #[arg(long)]
        body: String,
        /// A path the recipient should read; may be repeated
        #[arg(long = "ref")]
        refs: Vec<String>,
    },
    /// Print this session's unread mail and mark it read
    Inbox {
        /// Leave the mail unread
        #[arg(long)]
        peek: bool,
    },
    /// Answer an agent hook whose payload is on stdin
    Hook,
    /// Return at once, and mail this session when the command exits 0, trying every 30 s
    When {
        /// The text of the mail
        #[arg(long)]
        body: String,
        /// Wait in this process instead of a detached one
        #[arg(long, hide = true)]
        foreground: bool,
        #[arg(last = true, required = true)]
        command: Vec<String>,
    },
}

fn kind(text: &str) -> Result<Kind, String> {
    let from: StrDeserializer<'_, ValueError> = text.into_deserializer();
    Kind::deserialize(from).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hmail: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: Cmd) -> Result<(), Box<dyn Error>> {
    let post = Post::from_env()?;
    let dir = std::env::current_dir()?;
    match command {
        Cmd::Send {
            to,
            kind,
            body,
            refs,
        } => {
            for report in post.send(&dir, to, kind, body, refs)? {
                println!("{}: {}", report.to, report.delivery.as_str());
            }
        }
        Cmd::Inbox { peek } => {
            let seat = post.layout.seat_of(&dir).ok_or(MailError::NoTask)?;
            let unread = post.mailbox.inbox(&seat.task, &seat.name, !peek)?;
            if !unread.is_empty() {
                println!("{}", render(&unread));
            }
        }
        Cmd::Hook => {
            let input: HookInput = serde_json::from_reader(std::io::stdin())?;
            let project = std::env::var_os("CLAUDE_PROJECT_DIR").map(PathBuf::from);
            if let Some(out) = deliver(&input, project.as_deref(), &post.layout, &post.mailbox)? {
                println!("{out}");
            }
        }
        Cmd::When {
            body,
            foreground,
            command,
        } => {
            let seat = post.layout.seat_of(&dir).ok_or(MailError::NoTask)?;
            let name = seat.name.clone();
            let watch = Watch::claim(&post.mailbox, seat, body.clone(), command.clone())?;
            if foreground {
                watch.run(&post.layout, &post.mailbox, &post.sessions, INTERVAL)?;
                return Ok(());
            }
            drop(watch);
            let started = Command::new("setsid")
                .arg("-f")
                .arg(std::env::current_exe()?)
                .args(["when", "--foreground", "--body", &body, "--"])
                .args(&command)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()?;
            if !started.success() {
                return Err("setsid could not start the wait".into());
            }
            println!("waiting; `{name}` is mailed when the command succeeds");
        }
    }
    Ok(())
}
