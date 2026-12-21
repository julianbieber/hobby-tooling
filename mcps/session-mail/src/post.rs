//! The mail of the session in a given directory, on this machine's real paths.

use std::path::{Path, PathBuf};

use crate::layout::Layout;
use crate::mail::{Kind, MailError, Mailbox, Outgoing};
use crate::wake::{Report, Sessions};

/// Everything a session needs to use its task's mail.
#[derive(Debug, Clone)]
pub struct Post {
    pub layout: Layout,
    pub mailbox: Mailbox,
    pub sessions: Sessions,
}

impl Post {
    pub fn from_env() -> Result<Self, MailError> {
        let home = dirs::home_dir().ok_or(MailError::NoBase)?;
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".cache"));
        Ok(Self {
            layout: Layout::under(&home),
            mailbox: Mailbox::new(runtime.join("hobby-mail")),
            sessions: Sessions::new(runtime.join("hobby-session-state")),
        })
    }

    /// Sends from the session whose directory this is, and wakes the recipients it can.
    pub fn send(
        &self,
        dir: &Path,
        to: String,
        kind: Kind,
        body: String,
        refs: Vec<String>,
    ) -> Result<Vec<Report>, MailError> {
        let seat = self.layout.seat_of(dir).ok_or(MailError::NoTask)?;
        let out = Outgoing {
            from: seat.name,
            to,
            kind,
            refs,
            body,
        };
        let known = self.layout.names(&seat.task);
        let sent = self.mailbox.send(&seat.task, &known, out)?;
        Ok(self.sessions.wake(&self.layout, &seat.task, &sent))
    }
}
