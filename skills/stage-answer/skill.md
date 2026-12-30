---
name: stage-answer
description: Stage answer of a research aspect — answer the brief's question into findings.md, from the docs, the code or a spike in the aspect's worktree
allowed-tools: Skill, Read, Write, Edit, WebSearch, mcp__hwt__task_here, mcp__hwt__aspect_stage, Bash(pwd:*), Bash(date:*), Bash(ls:*), Bash(rg:*), Bash(git status:*), Bash(git log:*), Bash(git diff:*), Bash(cargo:*), Bash(hresearch:*)
---

| | |
|---|---|
| **runs in** | a research aspect |
| **reads** | `brief.md`; the task's `issue.md` and `business-context.md` |
| **writes** | `findings.md`, and `research/` cards, in the record dir |
| **stops** | never |
| **next** | `close` |

Tools named without a server are the `hwt` MCP server's.
`task_here` gives the record dir, the brief and the task's
notes. Change nothing outside the aspect's worktree and its record dir. What
the task's notes already say is not asked again.

## Answer

- A question about a library, engine or API, which techniques exist, or how a
  mechanism works → the `research` skill. Its cards land in this aspect's
  `research/` dir.
- A question only the code can answer → read it, and **spike in this
  worktree**: a throwaway test, a benchmark, a prototype. The worktree is
  scratch. Commit to it only if keeping the spike is useful to the task; never
  push.
- Stay inside the brief's question and its "Out of scope". A second question
  that turns up goes into the findings as an open question.

## `findings.md`

```markdown
---
title: "TASK — Findings: NAME"
created: YYYY-MM-DD
tags:
  - aspect
  - findings
---

## Answer
<one paragraph; the answer itself, first>

## Evidence
- <a fact, and where it was verified: file:line, a research card, a link, a
  command and its output>

## Consequence for the task
<what the task can now decide or do — stated as an observation, never as a
decision made on my behalf>

## Open questions
- <what this run could not settle, or "none">

## Spikes
- <commits or files in the worktree worth looking at, or "none">
```

Every line in Evidence is something you verified. A claim you could not verify
goes under Open questions.

## Exit

`aspect_stage(stage: "close")`, load `stage-close`. A follow-up question from me
after the aspect is reported continues it: update `findings.md` and leave the
state as it is.
