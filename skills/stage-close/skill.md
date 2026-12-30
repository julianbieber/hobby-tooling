---
name: stage-close
description: Stage close of an aspect — wait for a code aspect's PR to merge, write the journal entry, and mark the task done, or report a named aspect's outcome and open items to its task
allowed-tools: Skill, Read, Edit, mcp__session-mail__mail_send, mcp__session-mail__mail_inbox, mcp__hwt__task_here, mcp__hwt__task_done, mcp__hwt__task_unblock, mcp__hwt__aspect_stage, mcp__session-mail__mail_when, Bash(pwd:*), Bash(date:*), Bash(ls:*), Bash(jaq:*), Bash(git log:*), Bash(gh pr view:*)
---

| | |
|---|---|
| **runs in** | a code aspect I approved at `land`, or a research aspect with its `findings.md` |
| **reads** | `pr` in the record; `findings.md`, `land.md`, `decisions.md` in the record dir |
| **writes** | a journal entry; in a named aspect `state`, `outcome` and `open_items` in `aspect.json`, and a mail to the task's session; in an unnamed one the task's done mark |
| **stops** | never for a question; it waits for the merge, and stops on a PR closed unmerged or when `task_done` refuses |
| **next** | `done` |

Tools named without a server are the `hwt` MCP server's.
`task_here` gives the record dir, `kind`, `name` and the
task's notes.

## 1. A code aspect is done once its PR has merged

`gh pr view <pr> --json state -q .state`:

- `OPEN` → start the wait, which returns at once and mails this session, then
  `aspect_stage(stage: "close", waiting_on: "mark ready and merge <url>")` and end
  the turn:
  `mail_when` of the `session-mail` server, with `body` `<url> is merged or
  closed: go on with /task-build` and `command`
  `["sh", "-c", "gh pr view <url> --json state -q .state | grep -qE 'MERGED|CLOSED'"]`.
  `already waiting` means the wait still runs.
- `CLOSED` → say the PR was closed unmerged, and stop for my decision.
- `MERGED` → go on.

A change pushed to the default branch on my word has no PR to wait for. A
research aspect skips this step.

## 2. Journal

A code aspect: `journal-write` — the goal, what changed, the evidence, what is
still open, and what `land.md` shows my page got wrong. A research aspect
writes none: its `findings.md` is the record.

## 3. Report to the task (a named aspect only)

**`aspect.json` is the aspect's whole record for its task.** Never write the
task's `issue.md` or journal from here.

1. In `<record>/aspect.json` (Edit, keep every other key):
   - `state`: `done` for a code aspect, `reported` for a research one;
   - `outcome`: one paragraph on what came out, with the PR for code;
   - `open_items`: every item under Open questions in `findings.md`, or under
     `## Open` of this aspect's newest journal entry, as
     `{"text": "...", "issue": null}`; `[]` when there are none. `issue`
     becomes `<project>/<topic>/<task>` once a task of its own covers the
     item; whoever files that issue sets it.
2. A research aspect lifts what waits on it: for each `<project>/<task>` in
   `blocks`, `task_unblock(task, project)`. A code aspect's
   waits are on its PR and lift when that merges.
3. `mail_send` to `main`, kind `done`, the full path of `aspect.json` in
   `refs`: `Aspect NAME finished: read its aspect.json, then go on with
   /task-build.` `not_running` needs nothing more: the record is on disk.

## 4. Mark the task done (an unnamed aspect only)

`task_done`, without asking me. A refusal is never worked around: print
its reason and stop with `aspect_stage(stage: "close", waiting_on: "<the reason>")`.
A named aspect never runs it: its task closes itself once every aspect is
finished.

## Exit

`aspect_stage(stage: "done")`. Print one line: the task or aspect, its PR or the
path of `findings.md`. Then list every item under `## Open` of the journal
entry, because a done task is hidden from `hdash`'s list. For a research aspect also
print the Answer paragraph.

Giving a task up is mine: `task_done(dropped: true)` is never called from here.
