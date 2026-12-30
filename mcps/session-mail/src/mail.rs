//! A task's mailbox: messages kept under the login session's runtime directory, with one
//! read position per recipient. Mail is gone after a reboot.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use crate::layout::TaskId;

const LOCK_WAIT: Duration = Duration::from_secs(10);
const LOCK_POLL: Duration = Duration::from_millis(20);
const BODY_MAX: usize = 4000;
const REFS_MAX: usize = 20;
/// The recipient that stands for every session of the task but the sender.
pub const ALL: &str = "*";

#[derive(Debug, thiserror::Error)]
pub enum MailError {
    #[error("this directory is in no hobby task or aspect worktree, so the session has no mailbox")]
    NoTask,
    #[error("no home or runtime directory to keep mail in")]
    NoBase,
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("timed out after {secs}s waiting for the mailbox lock of {task}")]
    LockTimeout { task: String, secs: u64 },
    #[error("unknown recipient {name:?}: this task's sessions are {known:?}")]
    UnknownRecipient { name: String, known: Vec<String> },
    #[error("the body is empty")]
    EmptyBody,
    #[error(
        "the body has {0} characters; keep it under {BODY_MAX} and put the rest in a file you reference"
    )]
    BodyTooLong(usize),
    #[error("at most {REFS_MAX} refs")]
    TooManyRefs,
    #[error("serializing a message failed: {0}")]
    Serialize(#[from] serde_json::Error),
    #[error("already waiting for this command with this text")]
    AlreadyWaiting,
    #[error("no command to wait for")]
    NoCommand,
    #[error("the wait could not be started: {0}")]
    NoWait(io::Error),
}

impl MailError {
    pub(crate) fn io(path: &Path) -> impl FnOnce(io::Error) -> Self + '_ {
        move |source| Self::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

/// What a message asks of its recipient.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The sender's work is finished; its record says with what outcome.
    Done,
    /// The sender needs an answer to go on.
    Question,
    /// An answer to an earlier question.
    Answer,
    /// Information the recipient may need; no reply expected.
    Fyi,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Question => "question",
            Self::Answer => "answer",
            Self::Fyi => "fyi",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// Position in the task's mailbox, from 1.
    pub seq: u64,
    /// Seconds since the Unix epoch.
    pub ts: u64,
    pub from: String,
    pub to: String,
    pub kind: Kind,
    #[serde(default)]
    pub refs: Vec<String>,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct Outgoing {
    pub from: String,
    /// A session's name, or [`ALL`].
    pub to: String,
    pub kind: Kind,
    pub refs: Vec<String>,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct Mailbox {
    base: PathBuf,
}

impl Mailbox {
    pub fn new(base: PathBuf) -> Self {
        Self { base }
    }

    pub(crate) fn dir(&self, id: &TaskId) -> Result<PathBuf, MailError> {
        let dir = self.base.join(&id.project).join(&id.topic).join(&id.task);
        fs::create_dir_all(&dir).map_err(MailError::io(&dir))?;
        Ok(dir)
    }

    /// Stores a message. Refused when the recipient is not in `known`.
    pub fn send(&self, id: &TaskId, known: &[String], out: Outgoing) -> Result<Message, MailError> {
        let body = out.body.trim().to_owned();
        if body.is_empty() {
            return Err(MailError::EmptyBody);
        }
        let len = body.chars().count();
        if len > BODY_MAX {
            return Err(MailError::BodyTooLong(len));
        }
        if out.refs.len() > REFS_MAX {
            return Err(MailError::TooManyRefs);
        }
        if out.to != ALL && !known.contains(&out.to) {
            return Err(MailError::UnknownRecipient {
                name: out.to,
                known: known.to_vec(),
            });
        }
        let dir = self.dir(id)?;
        let _lock = lock(&dir, id)?;
        let log = dir.join("mail.jsonl");
        let message = Message {
            seq: read_log(&log)?.last().map_or(1, |m| m.seq + 1),
            ts: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            from: out.from,
            to: out.to,
            kind: out.kind,
            refs: out.refs,
            body,
        };
        let line = serde_json::to_string(&message)? + "\n";
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .and_then(|mut f| f.write_all(line.as_bytes()))
            .map_err(MailError::io(&log))?;
        Ok(message)
    }

    /// The reader's unread messages, oldest first; with `ack` they count as read
    /// from then on.
    pub fn inbox(&self, id: &TaskId, reader: &str, ack: bool) -> Result<Vec<Message>, MailError> {
        let dir = self.dir(id)?;
        let _lock = lock(&dir, id)?;
        let cursor_file = dir.join(format!("cursor.{reader}"));
        let cursor = read_cursor(&cursor_file)?;
        let unread: Vec<Message> = read_log(&dir.join("mail.jsonl"))?
            .into_iter()
            .filter(|m| m.seq > cursor && reaches(m, reader))
            .collect();
        if ack && let Some(last) = unread.last() {
            fs::write(&cursor_file, last.seq.to_string()).map_err(MailError::io(&cursor_file))?;
        }
        Ok(unread)
    }
}

fn reaches(m: &Message, reader: &str) -> bool {
    m.to == reader || (m.to == ALL && m.from != reader)
}

fn lock(dir: &Path, id: &TaskId) -> Result<File, MailError> {
    let path = dir.join("lock");
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(MailError::io(&path))?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if start.elapsed() < LOCK_WAIT => {
                std::thread::sleep(LOCK_POLL);
            }
            Err(TryLockError::WouldBlock) => {
                return Err(MailError::LockTimeout {
                    task: id.to_string(),
                    secs: LOCK_WAIT.as_secs(),
                });
            }
            Err(TryLockError::Error(source)) => return Err(MailError::Io { path, source }),
        }
    }
}

fn read_log(path: &Path) -> Result<Vec<Message>, MailError> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(MailError::io(path)(source)),
    };
    Ok(BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|l| serde_json::from_str(&l).ok())
        .collect())
}

fn read_cursor(path: &Path) -> Result<u64, MailError> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(s.trim().parse().unwrap_or(0)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(source) => Err(MailError::io(path)(source)),
    }
}

/// The messages as the text a session is shown.
pub fn render(messages: &[Message]) -> String {
    messages
        .iter()
        .map(|m| {
            let refs = if m.refs.is_empty() {
                String::new()
            } else {
                format!("\n  refs: {}", m.refs.join(", "))
            };
            let kind = m.kind.as_str();
            format!("#{} {kind} from {}:\n  {}{refs}", m.seq, m.from, m.body)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, Mailbox, TaskId, Vec<String>) {
        let tmp = tempfile::tempdir().unwrap();
        let mail = Mailbox::new(tmp.path().join("mail"));
        let id = TaskId {
            project: "p".into(),
            topic: "t".into(),
            task: "k".into(),
        };
        (
            tmp,
            mail,
            id,
            vec!["main".into(), "api".into(), "ui".into()],
        )
    }

    fn out(from: &str, to: &str, body: &str) -> Outgoing {
        Outgoing {
            from: from.into(),
            to: to.into(),
            kind: Kind::Fyi,
            refs: vec![],
            body: body.into(),
        }
    }

    fn seqs(messages: &[Message]) -> Vec<u64> {
        messages.iter().map(|m| m.seq).collect()
    }

    #[test]
    fn a_broadcast_reaches_everyone_but_its_sender() {
        let (_t, mail, id, known) = setup();
        mail.send(&id, &known, out("api", "ui", "one")).unwrap();
        mail.send(&id, &known, out("api", ALL, "two")).unwrap();
        assert_eq!(seqs(&mail.inbox(&id, "ui", false).unwrap()), [1, 2]);
        assert_eq!(seqs(&mail.inbox(&id, "main", false).unwrap()), [2]);
        assert!(mail.inbox(&id, "api", false).unwrap().is_empty());
    }

    #[test]
    fn a_session_can_mail_itself() {
        let (_t, mail, id, known) = setup();
        mail.send(&id, &known, out("api", "api", "merged")).unwrap();
        assert_eq!(seqs(&mail.inbox(&id, "api", false).unwrap()), [1]);
    }

    #[test]
    fn read_mail_does_not_come_back() {
        let (_t, mail, id, known) = setup();
        mail.send(&id, &known, out("api", "ui", "one")).unwrap();
        assert_eq!(seqs(&mail.inbox(&id, "ui", true).unwrap()), [1]);
        assert!(mail.inbox(&id, "ui", false).unwrap().is_empty());
        mail.send(&id, &known, out("api", "ui", "two")).unwrap();
        assert_eq!(seqs(&mail.inbox(&id, "ui", false).unwrap()), [2]);
    }

    #[test]
    fn unknown_recipients_and_bad_bodies_are_refused() {
        let (_t, mail, id, known) = setup();
        let send = |to: &str, body: &str| mail.send(&id, &known, out("api", to, body));
        assert!(matches!(
            send("nope", "x"),
            Err(MailError::UnknownRecipient { .. })
        ));
        assert!(matches!(send("ui", "  "), Err(MailError::EmptyBody)));
        assert!(matches!(
            send("ui", &"x".repeat(BODY_MAX + 1)),
            Err(MailError::BodyTooLong(_))
        ));
    }
}
