---
name: task-pickup
description: Pick up the work of the task or aspect this session was started in, from its notes — the one prompt every session that is to start work is launched with
allowed-tools: Skill, Read, Bash(pwd:*), Bash(ls:*), Bash(jaq:*)
---

Every session starts fresh in its directory; nothing here resumes a
conversation. Find the work from `pwd` and the notes, then load the skill that
owns it, with your skill tool, and follow that skill.

**This skill changes nothing.** The files named below are read only to choose the
skill. A goal or a brief found in them is not yet yours to act on: the work may
have to wait for a turn or an answer, and only the skill you load knows. Edit no
file and commit nothing before it is loaded.

Notes base: `~/fun_repos/hobby-mimisbrunnr/notes`.

## An aspect worktree

`pwd` is `~/fun_aspects/PROJECT/TOPIC/TASK/NAME`. Read
`notes/PROJECT/TOPIC/TASK/aspects/NAME/aspect.json`:

- `state` is `reported`, `done` or `closed` → the aspect is finished. Print
  its `outcome`, every `open_items` entry with no `issue`, and the full path of
  `findings.md` when there is one, then stop. A follow-up question from me in
  this session continues the aspect: update `findings.md` and keep the state.
- anything else, or no `aspect.json` state → load `task-aspect`.

## A task worktree

`pwd` is `~/fun_worktrees/PROJECT/TOPIC/TASK` or below it. Read
`notes/PROJECT/TOPIC/TASK/build-task.json`:

- it exists and its `phase` is not `done` → load `task-build`.
- otherwise → load `journal-resume`.

## Anywhere else

Say in one line that this is neither a task nor an aspect worktree, and stop.
