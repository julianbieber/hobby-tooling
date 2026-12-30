---
name: stage-implement
description: Stage implement of a code aspect — write the change from the plan without stopping for a choice, recording every design choice taken for my verdict at land
allowed-tools: Skill, Read, Write, Edit, mcp__hwt__task_here, mcp__hwt__aspect_stage, Bash(pwd:*), Bash(date:*), Bash(ls:*), Bash(rg:*), Bash(jaq:*), Bash(git status:*), Bash(git diff:*), Bash(git log:*), Bash(cargo:*), Bash(just:*)
---

| | |
|---|---|
| **runs in** | a code aspect, after `plan` |
| **reads** | the plan; `interface.md`; the task's `business-context.md` |
| **writes** | the code; `decisions.md` in the record dir; `todo` in the record |
| **stops** | only when no option is defensible without a fact I alone hold |
| **next** | `verify` |

Tools named without a server are the `hwt` MCP server's.
`task_here` gives the record dir and the task's notes. When
the record's `phase` is not `implement`, I asked for this stage by itself:
leave the record's `phase` alone.

A task waits longest when a question reaches me while I am on another one. So
this stage does not stop for a choice.

- **Work from the plan** and keep `todo` moving: one item `active`, a step
  found on the way inserted where it runs.
- **A design choice the frame did not settle**: take the option you would
  defend and record it. A question I leave unanswered is recorded as open and
  comes back at `land`.
- **An agreed interface item that does not survive the code** is changed, and
  recorded with what forced it — as is an item the interface round should have
  shown and did not.
- **Comments** follow the rule in `~/.claude-hobby/CLAUDE.md` as you go: a
  module header, and a public element's comment only where it tells the caller
  what the signature does not.

`decisions.md`, created on the first entry (front matter `title: "TASK —
Decisions"`, `created`, tag `decisions`):

```markdown
## Choices
- **<what was chosen>** over <the alternative>, because <why>. Verdict: —

## Interface deviations
- <item>: <the change>, forced by <what>

## Open
- <a question only I can answer>
```

## Exit

Every `todo` item `done` or `dropped` → `aspect_stage(stage: "verify")`, load
`stage-verify` in the same turn.
