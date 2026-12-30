---
name: stage-land
description: Stage land of a code aspect, my second sitting — on a draft PR with green CI, put before me what changes, my page compared with the code, the choices taken while implementing and everything that needs my decision, until I approve
allowed-tools: Skill, Read, Write, Edit, AskUserQuestion, mcp__hwt__task_here, mcp__hwt__aspect_stage, Bash(pwd:*), Bash(date:*), Bash(ls:*), Bash(rg:*), Bash(jaq:*), Bash(git status:*), Bash(git diff:*), Bash(git log:*), Bash(git show:*), Bash(git merge-base:*), Bash(git rev-parse:*), Bash(git add:*), Bash(git commit:*), Bash(git push:*), Bash(git -c sequence.editor=true rebase:*), Bash(git rebase --abort:*), Bash(gh pr view:*), Bash(gh pr edit:*), Bash(gh pr checks:*), Bash(gh pr ready:*), Bash(gh pr merge:*)
---

| | |
|---|---|
| **runs in** | a code aspect whose draft PR is green |
| **reads** | `understanding.md`, `decisions.md`, `evidence.md`, `interface.md` in the record dir; the PR; the diff |
| **writes** | `land.md` in the record dir; my verdicts into `decisions.md` |
| **stops** | always — it is printed again after every change I ask for |
| **next** | `close`, on my `approve` |

Tools named without a server are the `hwt` MCP server's.
`task_here` gives the record dir and `base`. When the record's
`phase` is not `land`, I asked for this stage by itself: leave the record's
`phase` alone.

**Nothing merges without my `approve`**, and I merge — unless I said in this
session that this PR may merge once its checks are green. Short enough to
clear in a gap; I zoom in on request. Print no critique of your own change:
reading the code is mine.

## Printed every time

`aspect_stage(stage: "land", waiting_on: "LAND — <pr url>")`, then:

- the PR link and its CI state;
- **what changes**, two or three sentences, for a user, not in files;
- **my page against the code**: per sentence under `Afterwards` in
  `understanding.md`, my sentence, what the code does at `file:line`, and
  `match` or `mismatch` — a mismatch says plainly what differs. Behaviour the
  change has and the page does not mention is listed too. No page → `no page`.
  Written to `land.md` (front matter `title: "TASK — Land"`, `created`, tag
  `land`);
- **choices taken**: each entry under `Choices` in `decisions.md`, or `none`;
- **interface deviations**, one line each, or `none`; left out when there was
  no interface round;
- **evidence** in one line, plus what `evidence.md` lists as skipped locally;
- **what needs my decision**, only that: each mismatch (`code` = the code
  changes, `page` = I change the page, whose full path you print, from `/home`
  on, alone on its line); each choice (`kept` or `overruled`); everything under
  `For land` in `evidence.md`; every entry under `Open` in `decisions.md`.
  None → `nothing to decide`;
- the commit subjects;
- *"Zoom: `design`, `diff`, `messages`, `delta`. Say `approve`, or tell me
  what to change."*

## Zooms

Each is printed, and the turn ends again.

- `design` — per module touched, its header and every public signature added,
  changed or removed, and whether it is agreed in `interface.md`, a deviation,
  or outside the round's scope; plus the standards budgets before and after.
- `diff` — the files, one line each, then the part I name.
- `messages` — every commit message and the PR body, with the source of each
  reason.
- `delta` — `/hmml-extract --against <merge-base with origin/<base>>` writes
  `delta-<branch>.hmml` into the record dir; show it.

## After my answer

- A mismatch's verdict goes into `land.md` with my words; a page I changed is
  compared again.
- A choice's verdict replaces the `—` in `decisions.md`.
- **A change I ask for** is made as `stage-implement` and `stage-verify` make
  one, folded into the commit that owns it (a new commit only when none does),
  pushed with `--force-with-lease --force-if-includes`, and this stage is
  printed again. A message edit is a `git commit --fixup=reword:<sha>`.
- **`approve`** → `aspect_stage(stage: "close")`, load `stage-close`. With my
  permission to merge: `gh pr ready <url>`, then `gh pr merge <url> --rebase`
  once green — never `--admin` — noted in `evidence.md`; a refusal is a stop.
