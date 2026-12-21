# Build Task

| Field        | Value |
| ------------ | ----- |
| Type         | skill |
| Install path | `~/.claude-hobby/commands/task-build.md` → `/task-build` |
| Owner        | @julianbieber |
| Dependencies | the `stage-*` skills, `journal-resume`; nushell `hwt aspect here`, `hwt aspect stage`, `hwt aspect list`, `hwt done` |
| Status       | experimental |

## Description

The runner of the workflow. It finds the aspect a session is in, starts its
record when there is none, and loads the skill of the stage the aspect is in.
It holds no stage itself, except the report on a task that was split.

## Three blocks

The workflow is built from tasks, aspects and stages (`notes/hobby-tooling/llm_workflow/composable/business-context.md`, `## intent`):

| block | is | record | done when |
|---|---|---|---|
| task | a container: scope, business context, a set of aspects | `task.json`, `issue.md`, `business-context.md` | every aspect is finished |
| aspect | one branch with one result; its kind names a stage list | `build-task.json`, its brief, and `aspect.json` when it is a named one | its last stage has ended |
| stage | one skill, with stated reads, writes and stops | `phase` in `build-task.json`, and the file it writes | that file exists |

**All work is an aspect** (`## all-work-is-an-aspect`). A task that was not
split has one, unnamed: the task's worktree and branch, recorded in the task's
notes dir, with `issue.md` as its brief (`## single-aspect-home`). A named
aspect has a worktree under `~/fun_aspects` and its record under
`aspects/<name>/`. `hwt aspect here` answers which of the two a directory is,
so no stage carries a rule for it.

Before this, `/task-build` was one skill of 555 lines that ran the stages,
split the task, drove the queue of aspects and held a second variant of all of
it for a code aspect. A task either ran the stages itself or handed its work to
aspects, so every stage had two homes.

## The stages and what passes between them

```
code      split* ─▶ frame ─▶ plan ─▶ implement ─▶ verify ─▶ land ─▶ close
research  answer ─▶ close
          * only in a task's unnamed aspect, once
```

A stage is a skill of its own (`## stage-files`, `## recommendations-confirmed`):
a session loads the one it is in, a change to one stage touches one file, and a
stage can be run by itself on a branch written by hand. Stages hand over
through files in the aspect's record dir, never through the conversation:

| stage | writes | stops for me |
|---|---|---|
| `split` | aspects, tasks, `split` in the record | once, with the cut; not when it is one piece |
| `frame` | `business-context.md` (the task's), `interface.md`, `understanding.md` | every round, and the page |
| `plan` | `plan-<date>-<slug>.md`, `todo` | no; it waits for the aspects it comes after |
| `implement` | the code, `decisions.md` | no |
| `verify` | commits, a draft PR, `evidence.md` | only when CI is blocked by something else |
| `land` | `land.md`, my verdicts | yes |
| `close` | the journal entry; `outcome` in `aspect.json` | no; it waits for the merge |
| `answer` | `findings.md` | no |

`build-task.json` holds what is left: the stage, when it began, `waiting_on`,
the brief, `todo`, the PR. `hdash` and `htab` read `phase`, `todo` and
`waiting_on` from it, so where a session is can be read without opening it.

## Two sittings, because a task waits on me mid-task

A question that reached me while I was on another task sat until I got back.
So everything that needs me before code is asked in one sitting (`frame`),
everything after in one more (`land`), and the stretch between them does not
stop. A design choice made in `implement` is taken and recorded, and `land`
puts the list to me to keep or overrule
(`notes/hobby-tooling/llm_workflow/understanding/business-context.md`,
`## copy-work-approach`, `## rewrite-scope`).

## An aspect waits for the ones it comes after

Several code aspects started at once all frame at once, so the questions come
up front, and each implements only on a base that holds the ones before it
(`notes/hobby-tooling/llm_workflow/drop_auto_mode/business-context.md`,
`## questions-first`). The order is `after` in `aspect.json`: an aspect's own
`plan` stage waits for the aspects it names, then rebases. The plan is written
after that wait, on the base it is implemented on.

It was a queue first: `queue.json` in the task's notes, the task's session
moving one aspect at a time to `running` and mailing it its turn, and a plan
written early that was redone when the base had moved. That put a third state
machine beside the aspect's and the stage's (`notes/hobby-tooling/llm_workflow/composable/business-context.md`, `## queue-driver-open`).

## A task that was split

Its record is at stage `aspects`: this skill prints `hwt aspect list` and runs
`hwt done`, whose refusal means an aspect is unfinished. A finished aspect
mails the task's session, and the mail only says to read the record.

## Usage

```
/task-build "make the spawner respect the wave budget"
/task-build --issue
/task-build --notes
/task-build verify           # move to a stage and run it
/task-build --no-context     # frame without the business rounds
/task-build --no-split       # I already know this is one piece
/stage-verify                # one stage by itself, the record left alone
```

## Known Limitations

- Commit messages and the PR body are written to the rules in
  `~/.claude-hobby/CLAUDE.md`, but nothing verifies them.
- A record left by the workflow before this one is moved to the nearest stage
  on its next run. The table for that stays in the skill for as long as such
  records exist in the notes.

## Installation

```bash
just install-skills
```
