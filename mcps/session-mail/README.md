# session-mail

| Field        | Value                                                              |
| ------------ | ------------------------------------------------------------------ |
| Type         | mcp (Rust source + binary) + CLI                                   |
| Install path | `~/.cargo/bin/hobby-session-mail-mcp`, `~/.cargo/bin/hmail`        |
| Dependencies | `zellij`, `setsid`, the `session-state` and `session-mail` hooks   |

Lets the agent sessions of one hobby task write to each other, whichever agent runs them, and
lets a session end its turn and be called back when a command succeeds.

A session is named by the directory it was started in: `main` in
`~/fun_worktrees/P/T/TASK`, the aspect's name in `~/fun_aspects/P/T/TASK/NAME`. Mail can go to
`main`, to any aspect in the task's notes, started or not, or to `*` for all but the sender.
Two sessions in one worktree share a name, and the first to read a message has it.

## Tools

- `mail_send(to, kind, body, refs?)` — `kind` is `done`, `question`, `answer` or `fyi`.
  Returns what became of the message for each recipient:

  | | |
  | --- | --- |
  | `woken` | its turn had ended; a prompt was typed into its pane |
  | `busy` | it is mid-turn and gets the mail when the turn ends |
  | `waits_on_user` | a permission prompt or question is open; nothing is typed into it |
  | `drafting` | its prompt holds a draft, or cannot be read while the pane is focused; nothing is typed |
  | `not_running` | it gets the mail when it starts |

- `mail_inbox()` — the unread mail, which then counts as read.
- `mail_when(body, command)` — `hmail when`, below; `command` is the program and its arguments
  as a list.

## CLI

```bash
hmail send main --kind done --body 'api finished' --ref /path/to/aspect.json
hmail inbox --peek
hmail when --body 'the build is green' -- sh -c 'gh pr checks 12 | grep -q pass'
```

`hmail when` returns at once. A detached process tries the command every 30 s and mails the
session when it exits 0; while the session cannot be woken, it keeps trying until the mail is
read. The same wait started twice is refused with `already waiting`. `hmail hook` answers the
[`session-mail`](../../hooks/session-mail/README.md) hook.

## Files

`$XDG_RUNTIME_DIR/hobby-mail/PROJECT/TOPIC/TASK/`: `mail.jsonl`, one `cursor.<name>` per
reader, one `when.<hash>` per wait, and `lock`. All of it is gone after a reboot.

## Install

`just install-mcps` builds both and registers the server for Claude; `just install-vibe`
registers it for Vibe.
