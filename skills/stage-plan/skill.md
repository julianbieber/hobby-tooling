---
name: stage-plan
description: Stage plan of a code aspect — wait for the aspects this one comes after, bring the branch onto its base, and write the short plan the implementation works from
allowed-tools: Skill, Read, Write, Edit, mcp__hwt__task_here, mcp__hwt__aspect_start, mcp__hwt__aspect_stage, mcp__session-mail__mail_when, Bash(pwd:*), Bash(date:*), Bash(ls:*), Bash(rg:*), Bash(jaq:*), Bash(git status:*), Bash(git log:*), Bash(git diff:*), Bash(git rev-parse:*)
---

| | |
|---|---|
| **runs in** | a code aspect, after `frame` |
| **reads** | the brief; the task's `business-context.md`; `interface.md` and `understanding.md` in the record dir; `after` of the aspect |
| **writes** | `plan-<YYYY-MM-DD>-<slug>.md` in the record dir; `plan` and `todo` in the record |
| **stops** | never for a question; it waits while an aspect it comes after is unfinished |
| **next** | `implement` |

Tools named without a server are the `hwt` MCP server's.
`task_here` gives the record dir, `after`, `base` and the
task's notes. When the record's `phase` is not `plan`, I asked for this stage
by itself: write the plan and leave the record's `phase` alone.

## 1. Wait for what this aspect comes after

Only with a non-empty `after`. An aspect is finished when the `state` in its
`<task_notes>/aspects/<name>/aspect.json` is `done`, `reported` or `closed`.

- **One is unfinished** → start the wait, which returns at once and mails this
  session, then `aspect_stage(stage: "plan", waiting_on: "aspect <name> to finish")`
  and end the turn:
  `mail_when` of the `session-mail` server, with `body` `the aspects this one
  comes after have finished: go on with /task-build` and `command`
  `["jaq", "-e", "-s", "all(.[]; .state == \"done\" or .state == \"reported\" or .state == \"closed\")", "<each aspect.json>"]`.
  `already waiting` means the wait still runs. Never read the other aspect's
  code, plan or diff.
- **All are finished** → `aspect_start(name, open_tab: false, rebase: true)`, so the
  branch stands on a base that holds them. A conflict is aborted: print it,
  stop with `--waiting-on 'rebase conflict onto <base>'`.

  Then read what landed: `git log --stat <HEAD before the rebase>..HEAD`. A
  landed commit that makes an agreed item of `interface.md` or a sentence under
  `Afterwards` in `understanding.md` untrue is a stop: name the item or the
  sentence and the commit, and I change it or say it stands.

## 2. The plan

One short file in the record dir, in the plan format of
`~/.claude-hobby/CLAUDE.md`, a new file per planning session. Steps in working
order, one line each, naming files, citing the `business-context.md` handle a
step honours and the `interface.md` item it builds. What landed in step 1 and
changed the approach goes under Open Questions.

Record `plan`, seed `todo` from the steps, all `pending`.

## Exit

Print the plan's full path, then `aspect_stage(stage: "implement")` and load
`stage-implement` in the same turn.
