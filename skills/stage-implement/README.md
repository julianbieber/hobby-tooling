# Stage: implement

| Field        | Value |
| ------------ | ----- |
| Type         | skill |
| Install path | `~/.claude-hobby/commands/stage-implement.md` → `/stage-implement` |
| Owner        | @julianbieber |
| Dependencies | nushell `hwt aspect` |
| Status       | experimental |

## Description

Writes the change from the plan without stopping for a choice. A design choice
the frame did not settle is taken and written to `decisions.md`, with the
alternative and the reason; an agreed interface item the code could not keep
is recorded there too. `land` puts all of it to me.

## Installation

```bash
just install-skills
```
