---
name: stage-split
description: Stage split of a task — ask once, before any framing, whether the task is one piece of work or several, and on my go create the aspects and the tasks for later it was cut into
allowed-tools: Skill, Read, Edit, AskUserQuestion, mcp__hwt__task_here, mcp__hwt__task_block, mcp__hwt__aspect_start, mcp__hwt__aspect_stage, mcp__hwt__aspect_list, Bash(pwd:*), Bash(ls:*), Bash(rg:*), Bash(jaq:*), Bash(git status:*), Bash(git log:*), Bash(gh pr list:*)
---

| | |
|---|---|
| **runs in** | a task's unnamed aspect, once, before `frame` |
| **reads** | the brief, `issue.md`, the Task shaping rules in `~/.claude-hobby/CLAUDE.md` |
| **writes** | `split` in the record; aspects through `/aspect`; tasks through `/issue-create` |
| **stops** | once, with the proposed cut — not at all when the task is one piece |
| **next** | `frame` when it is one piece; `aspects` when it was cut |

Tools named without a server are the `hwt` MCP server's.
`task_here` gives the record dir and the task's notes.

A piece cut off is **an aspect** (part of this task, worked in a tab now or
later, before `task_done`) or **a task** for later (its own card). There is no
third. Commits never move between branches, so a branch that already holds
work is not split: `split: {"outcome": "none", "reason": "task already in
flight"}`, `frame`.

## Assess

1. **Read the whole task**; from a bare description also run `journal-resume`.
2. **Draft the cut as deliverables** — the order in which a player or a caller
   gains capability — before looking at the code layout.
3. **Test each candidate against the Task shaping rules**, stating each
   failure and its re-cut: a layer becomes a vertical slice; an open question
   becomes its own item (a research aspect when its answer is a file); state
   to remember is pulled into the piece or made an aspect that exists now.
4. **Check the set**: every piece stands alone (rule 3), and nothing is left to
   remember once all have merged (rule 5). Name the files two pieces share.
5. **Fewer than two survivors** → `split: {"outcome": "none", "reason": …}` in
   the record, one line, `aspect_stage(stage: "frame")`, load `stage-frame`. This is
   the expected answer; never manufacture a split.

## The stop

`aspect_stage(stage: "split", waiting_on: "edit the split, then say continue")`.
Print:

- the end state, in one or two sentences;
- a table of pieces: name; aspect (`code` or `research`, `now` or `later`, its
  base when not the default branch, the aspects it comes `after`) or task; the
  user-visible behaviour; the done-when; the files it owns; any `enabling`
  label with what it unlocks;
- the rejected candidates, each with the rule it failed;
- the two set checks, `pass` or the failing pair;
- *"Edit, merge or drop any piece, then say continue and I'll create them. Say
  `no split` and I'll carry on as one task."*

`no split` → `split: {"outcome": "none", "reason": "my call"}`, `frame`.

## On my go

1. **Each aspect**, in the order they are to be worked, through the `aspect`
   skill: the work, its kind, `--base` when it has one, `--after` naming the
   code aspect before it, and `--later` for every one — nothing is started
   yet.
2. **Each task** through `/issue-create`, naming this task in its context. One
   that waits on an aspect gets
   `task_block(reason: "waits on aspect <name> of <this task>", task, project)`,
   and `"<p>/<t>"` is added to `blocks` in that aspect's `aspect.json`.
3. `split: {"outcome": "split", "reason": …}`, `aspect_stage(stage: "aspects")`.
4. `journal-write` once: the decomposition, why each cut fell where it did,
   and the rejected candidates. `## Current State` says to read
   `aspect_list`.
5. `aspect_start(<name>)` for every aspect worked now. All of them open at
   once: each code aspect frames in its own tab right away, and its `plan`
   stage waits for the aspects it comes after. A rebase conflict is aborted:
   stop and tell me.
6. Print each aspect with its kind, what it follows and whether its tab is
   open, and each task filed. Then go on with `/task-build`, whose stage
   `aspects` reports on them.
