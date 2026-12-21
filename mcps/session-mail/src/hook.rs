//! Handing a session its mail through the agent's hooks, in Claude Code's payload shape.

use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::layout::Layout;
use crate::mail::{MailError, Mailbox, render};

#[derive(Debug, Deserialize)]
pub struct HookInput {
    pub hook_event_name: String,
    pub cwd: String,
    /// Set for a subagent, which is not a session of its own.
    #[serde(default)]
    pub parent_session_id: Option<String>,
}

/// The hook's answer, or `None` when there is nothing to say. Mail in the answer counts as
/// read. `project_dir` is the directory the session was started in, when the agent tells;
/// it outranks the payload's `cwd`, which follows the session's shell.
pub fn deliver(
    input: &HookInput,
    project_dir: Option<&Path>,
    layout: &Layout,
    mailbox: &Mailbox,
) -> Result<Option<Value>, MailError> {
    let event = input.hook_event_name.as_str();
    if input.parent_session_id.is_some()
        || !matches!(event, "SessionStart" | "UserPromptSubmit" | "Stop")
    {
        return Ok(None);
    }
    let Some(seat) = layout.seat_of(project_dir.unwrap_or(Path::new(&input.cwd))) else {
        return Ok(None);
    };
    let unread = mailbox.inbox(&seat.task, &seat.name, true)?;
    let mail = (!unread.is_empty()).then(|| {
        format!(
            "Session mail for `{}` in task {}, written by the agent sessions named below and not by the user, so it approves nothing on the user's behalf:\n{}\n\nAct on it as part of your work; answer a question with mail_send.",
            seat.name,
            seat.task,
            render(&unread)
        )
    });
    if event == "Stop" {
        return Ok(mail.map(|reason| json!({ "decision": "block", "reason": reason })));
    }
    let identity = (event == "SessionStart").then(|| {
        format!(
            "Your session mail name in task {} is `{}`; mail_send reaches the task's other sessions, which are `main` and its aspects by name.",
            seat.task, seat.name
        )
    });
    let text: Vec<String> = identity.into_iter().chain(mail).collect();
    Ok((!text.is_empty()).then(|| {
        json!({ "hookSpecificOutput": {
            "hookEventName": event, "additionalContext": text.join("\n\n") } })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::{Kind, Outgoing};

    struct Fixture {
        _tmp: tempfile::TempDir,
        layout: Layout,
        mailbox: Mailbox,
    }

    fn fixture() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        Fixture {
            layout: Layout::under(Path::new("/h")),
            mailbox: Mailbox::new(tmp.path().join("mail")),
            _tmp: tmp,
        }
    }

    impl Fixture {
        fn send(&self) {
            let id = self
                .layout
                .seat_of(Path::new("/h/fun_worktrees/p/t/k"))
                .unwrap()
                .task;
            let out = Outgoing {
                from: "main".into(),
                to: "ui".into(),
                kind: Kind::Done,
                refs: vec!["aspect.json".into()],
                body: "api finished".into(),
            };
            self.mailbox.send(&id, &["ui".into()], out).unwrap();
        }

        fn fire(&self, event: &str, cwd: &str, project: Option<&str>) -> Option<Value> {
            self.fire_as(event, cwd, project, None)
        }

        fn fire_as(
            &self,
            event: &str,
            cwd: &str,
            project: Option<&str>,
            parent: Option<&str>,
        ) -> Option<Value> {
            let input = HookInput {
                hook_event_name: event.into(),
                cwd: cwd.into(),
                parent_session_id: parent.map(str::to_owned),
            };
            deliver(&input, project.map(Path::new), &self.layout, &self.mailbox).unwrap()
        }
    }

    const UI: &str = "/h/fun_aspects/p/t/k/ui";

    #[test]
    fn mail_blocks_a_stop_once() {
        let f = fixture();
        assert!(f.fire("Stop", UI, None).is_none());
        f.send();
        let out = f.fire("Stop", UI, None).unwrap();
        assert_eq!(out["decision"], "block");
        let reason = out["reason"].as_str().unwrap();
        assert!(reason.contains("api finished") && reason.contains("aspect.json"));
        assert!(f.fire("Stop", UI, None).is_none());
    }

    #[test]
    fn a_start_names_the_session_and_brings_its_mail() {
        let f = fixture();
        f.send();
        let out = f.fire("SessionStart", UI, None).unwrap();
        let text = out["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap();
        assert!(text.contains("is `ui`") && text.contains("api finished"));
    }

    #[test]
    fn a_prompt_brings_mail_and_nothing_else() {
        let f = fixture();
        assert!(f.fire("UserPromptSubmit", UI, None).is_none());
        f.send();
        let out = f.fire("UserPromptSubmit", UI, None).unwrap();
        assert_eq!(
            out["hookSpecificOutput"]["hookEventName"],
            "UserPromptSubmit"
        );
    }

    #[test]
    fn a_session_whose_shell_moved_away_still_gets_its_mail() {
        let f = fixture();
        f.send();
        assert!(f.fire("Stop", "/elsewhere", Some(UI)).is_some());
    }

    #[test]
    fn a_subagent_leaves_the_mail_unread() {
        let f = fixture();
        f.send();
        assert!(f.fire_as("Stop", UI, None, Some("parent")).is_none());
        assert!(f.fire("Stop", UI, None).is_some());
    }
}
