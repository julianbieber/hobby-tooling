---
name: task-build
description: Run the aspect this session is in through its stages — find the aspect from the directory, start its record when it has none, and load the skill of the stage it is in; a task that was split into aspects is reported on and closed here
argument-hint: '[<description> | --issue | --notes] [<stage>] [--no-context] [--no-split]'
allowed-tools: Skill, Read, Write, Edit, Bash(nu -c:*), Bash(pwd:*), Bash(date:*), Bash(ls:*), Bash(jaq:*), Bash(git status:*), Bash(git log:*), Bash(gh pr view:*)
---

The workflow has three blocks, and this skill only connects them:

- a **task** holds the scope, the business context and a set of aspects;
- an **aspect** is one branch with one result. A task that was not split has
  one, unnamed: the task's worktree and branch;
- a **stage** is one skill. It says at its top what it reads, what it writes
  and where it stops for me.

```
code      split* ─▶ frame ─▶ plan ─▶ implement ─▶ verify ─▶ land ─▶ close
research  answer ─▶ close
          * only in a task's unnamed aspect, once
```

My attention is taken at `split` (when it proposes a cut), `frame` and `land`.
`plan`, `implement` and `verify` do not stop for a choice.

`hwt …` below is run as `nu -c "use ~/.config/nushell/hwt.nu *; hwt …"`.

## 1. The aspect

`hwt aspect here | to json` gives `record` (the directory the aspect's files
live in), `task_notes`, `worktree`, `base`, `brief`, `kind`, `name`, `state`
and `after`. An error means this is neither a task nor an aspect worktree: say
so in one line and stop.

In a named aspect (`name` is not null):

- `state: open` → set `"state": "active"` in `<record>/aspect.json` (Edit, keep
  every other key);
- `state: pr` → `gh pr view <pr> --json state -q .state`: `MERGED` or `CLOSED`
  → the stage is `close`;
- `state: reported`, `done` or `closed` → print its `outcome` and stop.

## 2. The record

`<record>/build-task.json`, never committed. `hwt aspect stage <stage>
[--waiting-on '<text>']` writes `phase`, `phase_since`, `waiting_on` and
`written`; the other keys are edited in place by the stage that owns them:

```json
{ "phase": "frame", "phase_since": "<RFC 3339>", "written": "<RFC 3339>",
  "waiting_on": null,
  "brief_source": "issue|description|notes|brief", "brief": "<the brief>",
  "no_context": false,
  "split": { "outcome": "none|split", "reason": "<one line>" },
  "done_when": "<observation>",
  "frame": { "asked": [ "<question>" ], "context": "open|done",
             "interface": "open|done|none", "page": "open|done|skipped" },
  "plan": "<plan file name>",
  "todo": [ { "text": "<step>", "status": "pending|active|done|dropped" } ],
  "pr": "<url>", "ci_rounds": 0 }
```

**No record yet** → start one:

- `brief`, from the text after the skill's name: free text (verbatim,
  `description`), `--issue` (the task's `issue.md`), `--notes` or nothing in an
  unnamed aspect (`journal-resume` over the notes dir, plus `issue.md` when
  there is one), nothing in a named aspect (`brief.md`, source `brief`). A
  named aspect whose brief holds no answerable question and no describable
  change: ask me for it, once, in one line.
- `--no-context` is recorded as `no_context`.
- first stage: `answer` for kind `research`; `frame` for a named code aspect;
  `split` for an unnamed one — `frame` with `--no-split`, or when the branch
  already holds work (`git status --short`, commits ahead of `origin/<base>`),
  recording `split: {"outcome": "none", "reason": "task already in flight"}`.

Write `brief_source` and `brief`, then `hwt aspect stage <first stage>`.

**A stage named after the skill's name** (`/task-build verify`) →
`hwt aspect stage <stage>` first.

## 3. Run the stage

Say `{project, topic, task, aspect, stage}` in one line, then load the stage's
skill with your skill tool and follow it:

| `phase` | skill |
|---|---|
| `split` | `stage-split` |
| `frame` | `stage-frame` |
| `plan` | `stage-plan` |
| `implement` | `stage-implement` |
| `verify` | `stage-verify` |
| `land` | `stage-land` |
| `close` | `stage-close` |
| `answer` | `stage-answer` |
| `aspects` | below |
| `done` | print one line: the task or aspect, its PR, and stop |

**A `phase` not in the table** was left by an older workflow. Move it with
`hwt aspect stage`, say so in one line, and run the stage:

| older `phase` | stage |
|---|---|
| `assess-split` | `split` |
| `handed-off`, `queue` | `aspects` |
| `await-turn` | `plan`, after writing `after` into the aspect's `aspect.json`: the aspect before it in the task's `queue.json` |
| `await-review` | `land` |
| `journal` | `close` |
| any other | from the PR: none → `verify`, open → `land`, merged or closed → `close` |

A `frame` record of that workflow stays at `frame`: what `business-context.md`
already answers is not asked again.

A stage ends by moving the record to the next stage and loading that stage's
skill in the same turn, unless it stops for me. I can ask for something outside
the stages at any time: do it, then go on with the recorded stage.

## Stage `aspects` — a task that was split

The task's work lives in its aspects, and this session implements nothing.

1. `hwt aspect list`: print each aspect's kind, state, live PR state, outcome,
   what it follows, its `open_items` that have no `issue`, and
   `hwt aspect start <name>` beside each still `open`.
2. `hwt done`. A refusal only means an aspect is unfinished; it needs no
   confirmation from me, because the aspects are the whole of this task.

A status question, or mail from an aspect, is answered by running step 1 again,
never from what this session saw earlier.

## For every stage

- **A stop** is: `hwt aspect stage <this stage> --waiting-on '<what I decide or
  do>'`, a short summary of what I do next, and the end of the turn. Nothing is
  checked out at a stop.
- **`todo`** is what `hdash` and `htab` show. `plan` seeds it; after that
  exactly one item is `active` while work is under way, items only change
  status, and a step found on the way is inserted where it runs.
- **One branch.** Work found on the way that belongs to this task but not to
  this branch is an aspect (`/aspect`); work that does not belong to this task
  is a task for later (`/issue-create`).
- **The notes repo is never committed**; `hwt sync` carries it.
- A sub-skill's question is put to me, never answered for me.
