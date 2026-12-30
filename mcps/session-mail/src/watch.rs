//! Waiting for a command to succeed and mailing the session that asked, so an agent can end
//! its turn instead of holding it open.

use std::collections::hash_map::DefaultHasher;
use std::fs::{File, OpenOptions, TryLockError};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::layout::{Layout, Seat};
use crate::mail::{Kind, MailError, Mailbox, Outgoing};
use crate::post::Post;
use crate::wake::{Delivery, Sessions};

/// Waits in a process of its own that outlives the caller, for the session whose directory
/// `dir` is, and returns that session's name. The command runs in `dir`. Refused as
/// [`Watch::claim`] is.
pub fn start_detached(
    post: &Post,
    dir: &Path,
    body: String,
    command: Vec<String>,
) -> Result<String, MailError> {
    let seat = post.layout.seat_of(dir).ok_or(MailError::NoTask)?;
    let name = seat.name.clone();
    drop(Watch::claim(
        &post.mailbox,
        seat,
        body.clone(),
        command.clone(),
    )?);
    let hmail = std::env::current_exe()
        .map_err(MailError::NoWait)?
        .with_file_name("hmail");
    let started = Command::new("setsid")
        .arg("-f")
        .arg(hmail)
        .args(["when", "--foreground", "--body", &body, "--"])
        .args(&command)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(MailError::NoWait)?;
    if !started.success() {
        return Err(MailError::NoWait(std::io::Error::other(
            started.to_string(),
        )));
    }
    Ok(name)
}

/// A wait nobody else is running yet, held until dropped.
#[derive(Debug)]
pub struct Watch {
    seat: Seat,
    body: String,
    command: Vec<String>,
    _claim: File,
}

impl Watch {
    /// Refused with [`MailError::AlreadyWaiting`] while the same session waits for the same
    /// command with the same text.
    pub fn claim(
        mailbox: &Mailbox,
        seat: Seat,
        body: String,
        command: Vec<String>,
    ) -> Result<Self, MailError> {
        if body.trim().is_empty() {
            return Err(MailError::EmptyBody);
        }
        if command.is_empty() {
            return Err(MailError::NoCommand);
        }
        let mut hasher = DefaultHasher::new();
        (&seat.name, &body, &command).hash(&mut hasher);
        let path = mailbox
            .dir(&seat.task)?
            .join(format!("when.{:016x}", hasher.finish()));
        let claim = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(MailError::io(&path))?;
        match claim.try_lock() {
            Ok(()) => Ok(Self {
                seat,
                body,
                command,
                _claim: claim,
            }),
            Err(TryLockError::WouldBlock) => Err(MailError::AlreadyWaiting),
            Err(TryLockError::Error(source)) => Err(MailError::Io { path, source }),
        }
    }

    /// Runs the command every `interval` until it exits 0, then mails the session. When the
    /// session cannot be woken at that moment, keeps trying until it has read the mail or
    /// is gone.
    pub fn run(
        self,
        layout: &Layout,
        mailbox: &Mailbox,
        sessions: &Sessions,
        interval: Duration,
    ) -> Result<(), MailError> {
        while !succeeds(&self.command) {
            std::thread::sleep(interval);
        }
        let name = &self.seat.name;
        let id = &self.seat.task;
        let out = Outgoing {
            from: name.clone(),
            to: name.clone(),
            kind: Kind::Fyi,
            refs: Vec::new(),
            body: self.body,
        };
        let sent = mailbox.send(id, std::slice::from_ref(name), out)?;
        loop {
            let unread = mailbox.inbox(id, name, false)?;
            if !unread.iter().any(|m| m.seq == sent.seq) {
                return Ok(());
            }
            let reports = sessions.wake(layout, id, &sent);
            if reports
                .iter()
                .all(|r| matches!(r.delivery, Delivery::Woken | Delivery::NotRunning))
            {
                return Ok(());
            }
            std::thread::sleep(interval);
        }
    }
}

fn succeeds(command: &[String]) -> bool {
    let Some((program, args)) = command.split_first() else {
        return true;
    };
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn setup() -> (tempfile::TempDir, Layout, Mailbox, Seat) {
        let tmp = tempfile::tempdir().unwrap();
        let layout = Layout::under(Path::new("/h"));
        let mailbox = Mailbox::new(tmp.path().join("mail"));
        let seat = layout
            .seat_of(Path::new("/h/fun_aspects/p/t/k/api"))
            .unwrap();
        (tmp, layout, mailbox, seat)
    }

    #[test]
    fn the_session_is_mailed_once_the_command_succeeds() {
        let (tmp, layout, mailbox, seat) = setup();
        let count = tmp.path().join("count");
        let script = format!("echo x >> {0}; [ $(wc -l < {0}) -ge 3 ]", count.display());
        let command = vec!["sh".into(), "-c".into(), script];
        let sessions = Sessions::new(tmp.path().join("none"));
        Watch::claim(&mailbox, seat.clone(), "merged".into(), command)
            .unwrap()
            .run(&layout, &mailbox, &sessions, Duration::from_millis(5))
            .unwrap();
        let mail = mailbox.inbox(&seat.task, &seat.name, false).unwrap();
        assert_eq!(mail.len(), 1);
        assert_eq!(mail[0].body, "merged");
        assert_eq!(std::fs::read_to_string(count).unwrap().lines().count(), 3);
    }

    #[test]
    fn the_same_wait_is_not_started_twice() {
        let (_tmp, _layout, mailbox, seat) = setup();
        let claim =
            |body: &str| Watch::claim(&mailbox, seat.clone(), body.into(), vec!["false".into()]);
        let held = claim("merged").unwrap();
        assert!(matches!(claim("merged"), Err(MailError::AlreadyWaiting)));
        assert!(claim("other").is_ok());
        drop(held);
        assert!(claim("merged").is_ok());
        assert!(matches!(
            Watch::claim(&mailbox, seat.clone(), "merged".into(), Vec::new()),
            Err(MailError::NoCommand)
        ));
    }
}
