# Stage: close

| Field        | Value |
| ------------ | ----- |
| Type         | skill |
| Install path | `~/.claude-hobby/commands/stage-close.md` → `/stage-close` |
| Owner        | @julianbieber |
| Dependencies | `journal-write`, `hmail`, session mail; nushell `hwt aspect`, `hwt unblock`, `hwt done` |
| Status       | experimental |

## Description

Ends an aspect. A code aspect waits here for its PR to merge and then writes
the journal entry; a research aspect arrives with its `findings.md`. A named
aspect then reports to its task; a task that was not split is marked done.

## The report is `aspect.json`, and a mail says when to read it

No aspect writes the task's notes
(`notes/hobby-tooling/skills/a_split_tasks_notes_and_follow_ups_go/business-context.md`,
`## who-writes-parent`). `state`, `outcome` and `open_items` go into
`aspect.json`, and the mail to the task's session says only to read it. With
no session running nothing is lost: the record is on disk.

## Done means merged

The wait is `hmail when` around `gh pr view`, so the session's turn ends and
the merge calls it back. A PR closed unmerged stops the stage for my decision.

The task is then marked done without asking
(`notes/hobby-tooling/llm_workflow/close_marks_done/business-context.md`,
`## go`). `hwt done` checks the PRs and the aspects itself, so a refusal stops
the stage. What is still open is printed, because a done task leaves the
dashboard's list. Dropping a task stays my decision.

## Installation

```bash
just install-skills
```
