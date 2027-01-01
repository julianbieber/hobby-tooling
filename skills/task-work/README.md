# Task Work

| Field        | Value |
| ------------ | ----- |
| Type         | skill |
| Install path | `~/.claude-hobby/commands/task-work.md` → `/task-work` |
| Owner        | @julianbieber |
| Dependencies | the `stage-*` skills, `/task-review`, `hherd`, the `hwt` MCP server |
| Status       | experimental |

## Description

What a worker started by `hherd worker` runs. It shares stages and record with
`/task-build`, so a task can move between the two setups at any stage; only
`frame` and `land` are its own, because I am not in the session.

## Installation

```bash
just install-skills
```
