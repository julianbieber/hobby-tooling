# Coordinate

| Field        | Value |
| ------------ | ----- |
| Type         | skill |
| Install path | `~/.claude-hobby/commands/coordinate.md` → `/coordinate` |
| Owner        | @julianbieber |
| Dependencies | `hherd`, herdr, the `hwt` MCP server |
| Status       | experimental |

## Description

The one session I talk to in a project run with herdr. It keeps `goals.md`, writes
issues, starts workers with `hherd worker` and deals with each one that stops.
It is started by `hherd start <project>`.

## Installation

```bash
just install-skills
```
