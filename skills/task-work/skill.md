---
name: task-work
description: Work one task from its issue to its merged pull request as a worker in herdr — plan, implement and verify as /task-build does, then have a fresh reviewer read it and merge once checks and review allow it
---

You work the task whose worktree you are in. I do not read this session: the
project's coordinator does, through the notes. Tools named without a server
are the `hwt` MCP server's; `task_here` gives the record dir.

The stages, their skills and the record (`build-task.json`) are those of
`/task-build`, so either can go on where the other stopped. Two stages differ:

```
frame ─▶ plan ─▶ implement ─▶ verify ─▶ land ─▶ close
 here    stage-plan, -implement, -verify    here   stage-close
```

**A stop** is `aspect_stage(stage: "<this stage>", waiting_on: "<the question, with
what you found>")` and the end of the turn. The coordinator answers; the answer
is in `business-context.md`. Stop only for what I alone can tell or decide.
**Push after every commit**: an unpushed commit exists on one machine only.

## Where you are

Read `build-task.json`, `issue.md`, `business-context.md`, and the repo's
`AGENTS.md` or `CLAUDE.md`. Then look at the branch: `git status`, commits ahead
of the default branch, an open PR.

- No record, or `phase` is `split` or `frame` → `frame` below.
- `phase` is `aspects` → stop: the task was split and belongs to `/task-build`.
- `phase` is `land` → `land` below. Any other → that stage's skill.
- Work on the branch the record does not know is an earlier worker's. Read it
  and go on from it. A commit whose subject starts with `wip` is folded into the
  commits you make.

## frame

No questions are asked here: the coordinator agreed the issue with me. Write the record
with `brief_source: "issue"`, `split: {"outcome": "none", "reason": "worked by
/task-work"}`, `done_when` as `issue.md` states it, and `frame: {"asked": [],
"context": "done", "interface": "none", "page": "skipped"}`. An issue without a
done-when is a stop. Then `aspect_stage(stage: "plan")` and load `stage-plan`.

## plan, implement, verify

Follow the stage's skill. Where it puts something to me, stop as above. Where
`stage-verify` ends by loading `stage-land`, come back here instead. What
`evidence.md` lists under `For land` is yours to settle now; what you cannot is a
stop.

## land

1. **Only I can see it?** When the done-when needs me to look, listen or play,
   stop, with the exact command to run. Go on once my verdict is in
   `business-context.md`.
2. **Review.** Start a fresh agent (`general-purpose`) with this prompt and
   nothing else, so that it reads the change without your view of it:
   > Use the `task-review` skill on <pr url>. Record dir: <record dir>.
   > Worktree: <worktree>.
3. **`changes`** → fix each blocking finding, or write under it in `review.md` why it
   is wrong, with evidence. Fold, push, bring the checks back to green as
   `stage-verify` does, and have a fresh agent review again. A third `changes`
   is a stop.
4. **`approve`** → `hherd merge`. It names what is missing when it refuses. Never
   merge another way, and never write or edit a verdict yourself. A conflict:
   rebase onto the default branch, then checks and review again. No checks at
   all: a stop.
5. `aspect_stage(stage: "close")`, load `stage-close`.
