# Stage: split

| Field        | Value |
| ------------ | ----- |
| Type         | skill |
| Install path | `~/.claude-hobby/commands/stage-split.md` → `/stage-split` |
| Owner        | @julianbieber |
| Dependencies | `/aspect`, `/issue-create`, `journal-write`; nushell `hwt aspect`, `hwt block` |
| Status       | experimental |

## Description

Asks once, before any framing, whether a task is one piece of work or several
that each want their own branch, PR and tab, and on my go creates them. A
piece cut off is an **aspect** when it is part of this task — worked in a tab
now or later, finished before the task is — and a **task** when it is work for
some later point, with its own card. Both are judged by the five Task shaping
rules in `~/.claude-hobby/CLAUDE.md`.

Most tasks are one piece, and the stage is expected to say so in a line.

## Only a branch with no work on it is split

Commits never move between branches, so a task whose branch already holds work
is not split here; work found later is added with `/aspect`. A named aspect
never runs this stage, so an aspect does not split again.

## The aspects are created through `/aspect`

One place writes a brief. Each aspect is added with `--later`, the code ones
with `--after` naming the one before, and every one worked now is then started
at once.

## Installation

```bash
just install-skills
```
