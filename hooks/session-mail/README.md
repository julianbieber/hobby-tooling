# session-mail

**Events:** `SessionStart`, `UserPromptSubmit`, `Stop`; under Vibe `session_start`,
`pre_agent`, `post_agent` through [`vibe-adapter`](../vibe-adapter/README.md)
**Install:** `~/.claude-hobby/hooks/session-mail.sh` (`just install-hooks`), and
`just install-vibe` for Vibe
**Dependencies:** `hmail` (`just install-mcps`)

Delivers a session's mail: [`mcps/session-mail`](../../mcps/session-mail/README.md) says who
can write to whom and what a message is.

| Event | What the session gets |
| --- | --- |
| `SessionStart` | its mail name, and any unread mail |
| `UserPromptSubmit` | unread mail |
| `Stop` | unread mail as the reason the stop is blocked, so it acts on it now |

Mail handed over counts as read, so a stop is blocked at most once per message. A subagent
(`parent_session_id`) gets none. The session is named by the directory it was started in
(`CLAUDE_PROJECT_DIR`, else the payload's `cwd`).
