# Task Pickup

| Field        | Value                                                      |
| ------------ | ---------------------------------------------------------- |
| Type         | skill                                                      |
| Install path | `~/.claude-hobby/commands/task/pickup.md` → `/task:pickup` |
| Owner        | @julianbieber                                              |
| Dependencies | `/task:aspect`, `/task:build`, `journal:resume`            |
| Status       | experimental                                               |

## Description

How a session picks up its work from the notes, in one place. A launcher that
is to start work starts a fresh session with `/task:pickup` and nothing else;
which skill runs is decided here, from the directory and the state recorded in
the notes:

| where | state | runs |
| --- | --- | --- |
| aspect worktree | `open`, `active`, `pr` | `/task:aspect` |
| aspect worktree | `reported`, `done`, `closed` | prints the outcome, stays idle |
| task worktree | `build-task.json` with a phase not `done` | `/task:build` |
| task worktree | otherwise | `journal:resume` |

An aspect's tab is launched this way by `hcdev`. The task's own tab and
`hwt claude` start idle; `/task:pickup` is typed there when wanted.

## Sessions start fresh

Nothing resumes a conversation: a session starts new in its directory, and
what carries from one session to the next is the notes.
