---
description: Run a task end to end in two sittings of mine — FRAME (my component model synced with the code, the business context only I hold, the interface the change exposes, my prediction of the change) and LAND (my prediction compared with the code on a draft PR with green CI) — with implement and verify between them running without stops, the split into aspects assessed once up front, and my lines folded into my component models once the PR has merged
argument-hint: '[<description> | --issue | --notes] [<phase> | context | queue [<aspect>...]] [--no-context] [--no-split]'
allowed-tools: Skill, Read, Write, Edit, AskUserQuestion, ListAgents, SendMessage, Bash(hobby-struct-parser:*), Bash(pwd:*), Bash(date:*), Bash(ls:*), Bash(rg:*), Bash(git branch:*), Bash(git -C * status:*), Bash(git -C * diff:*), Bash(git -C * log:*), Bash(git -C * rev-parse:*), Bash(git -C * ls-files:*), Bash(git -C * merge-base:*), Bash(git status:*), Bash(git diff:*), Bash(git log:*), Bash(git merge-base:*), Bash(git rev-parse:*), Bash(git add:*), Bash(git commit:*), Bash(git push:*), Bash(git -c sequence.editor=true rebase:*), Bash(git rebase --abort:*), Bash(gh pr list:*), Bash(gh pr view:*), Bash(gh pr create:*), Bash(gh pr edit:*), Bash(gh pr ready:*), Bash(gh repo view:*), Bash(jaq:*), Bash(gh pr checks:*), Bash(gh pr merge:*), Bash(gh run list:*), Bash(gh run view:*), Bash(gh run rerun:*), Bash(nu -c:*), Bash(cargo:*), Bash(just:*)
---

Run a task end to end. Each rule below exists because of a problem I had; keep
the rule's intent when a case does not fit its letter. The work itself is done
by existing skills (`journal:resume`, `journal:write`, `comment-pass`,
`structure`, `hmml-extract`, `issue-create`, `task:aspect`); do not redo what
they own. If I ask for something off-pipeline, handle it, then re-anchor on the
current phase.

```
GATE S ─▶ FRAME ─▶ implement ─▶ verify ─▶ draft PR, CI green ─▶ LAND ─▶ I merge ─▶ fold, journal
(once)   (sitting 1)  └────────── no stops ──────────┘                (sitting 2)
```

## Rules

1. **My attention is taken in two sittings: FRAME and LAND.** A task waits
   longest when a question reaches me mid-task while I am on another one.
   Implement and verify never stop for a choice: take the option you would
   defend, record it in `decisions`, and LAND puts it to me. Stop mid-task only
   when no option is defensible without a fact only I hold; a question I leave
   unanswered goes to `open` and comes back only at LAND. Other stops: GATE S,
   the `/clear` after the model sync, and a CI failure that is not the diff's
   own. A stop means: set `waiting_on`, write the state file, print a short
   summary of what I do next, end the turn. **Create no worktree** at a stop.
2. **Reading the code is mine.** Nothing here reviews the diff: the delta is for
   me to read, `/comment-pass` looks at the comments and `/structure` counts.
   Do not add a review pass and do not print a critique of your own change.
3. **Nothing merges without my LAND.** Verify commits on the task branch and
   opens a **draft** PR, so LAND reads the final state with CI green. I mark it
   ready and merge (`## pr-before-gate-2`), unless I said in this session that
   this PR may merge once its checks are green (`## self-merge-permission` of
   `hobby-tooling/llm_workflow/drop_auto_mode`). Nothing is pushed to the
   default branch unless I say so in chat. A change to an open PR is folded
   (`git commit --fixup`, `git -c sequence.editor=true rebase -i --autosquash`)
   and pushed with `--force-with-lease --force-if-includes`. **The notes repo is
   never committed**: `hwt sync` carries it.
4. **Look it up before asking.** Anything the code, the notes, the docs or an
   earlier task can settle is looked up; only what I alone know is asked.
5. **Never invent a why.** A commit message or PR body states a reason only
   when it comes from my prompts, `business-context.md`, or a fact verified in
   this task (the rules in `~/.claude-hobby/CLAUDE.md`). Otherwise write
   `why: ?` in the proposal and LAND asks for it.
6. **The models are mine.** You write only the left-hand side of a model slot;
   every behaviour line is my words, copied verbatim. My answers in
   `business-context.md` are verbatim too, never smoothed.
7. **No machine attribution** — no `Co-Authored-By: Claude`, no
   `Claude-Session:` trailer, no `Generated with Claude Code` footer, no 🤖.

## Step 0 — task, state, phase

1. **Task** from `pwd`: `~/fun_worktrees/PROJECT/TOPIC/TASK`, the task dir is
   the worktree. Fallback: the branch name (skip `main`/`master`/`develop`).
   **A code aspect** runs from `~/fun_aspects/PROJECT/TOPIC/TASK/NAME` (started
   by `/task:aspect`); then for the whole run:
   - **the notes dir** is `notes/PROJECT/TOPIC/TASK/aspects/NAME/` — the state
     file, plan, journal, slot files and delta go there;
   - `business-context.md` stays the **task's**, at `notes/PROJECT/TOPIC/TASK/`;
   - the brief is the aspect's `brief.md`, with the task's `issue.md` as context;
   - **the base** is `aspect.json` `base`, else the default branch; the PR
     targets it;
   - `is_aspect: true`, which skips `assess-split`.

2. **Brief**, from the first argument: free text (recorded verbatim), `--issue`
   (the task's `issue.md`), `--notes` or nothing (`journal:resume` over the
   notes dir, plus `issue.md` when there is one), nothing in an aspect
   (`brief.md`). Record `brief_source` and `brief`; say the goal and next step
   in 2–4 lines.

3. **State** is
   `~/fun_repos/hobby-mimisbrunnr/notes/{project}/{topic}/{task}/build-task.json`,
   written at every transition and never committed:

   ```json
   { "phase": "assess-split", "brief_source": "issue|description|notes",
     "brief": "<the brief>", "plan": "<plan file name>", "hmml_delta": "",
     "no_context": false, "no_split": false, "is_aspect": false,
     "split": { "assessed": "<YYYY-MM-DD>", "outcome": "none|split", "reason": "<one line>" },
     "prior_art": "", "context_rounds": [ [ "<question>" ] ], "context_recorded": null,
     "models": [ { "component": "<slug>", "file": "model-<slug>.md", "slots": 0,
                   "synced": false, "predicted": false, "folded": false } ],
     "interface": { "form": "surface|decisions|none", "agreed": [ "<line>" ],
                    "deviations": [ { "item": "", "change": "", "reason": "" } ] },
     "decisions": [ { "choice": "", "over": "", "why": "", "verdict": null } ],
     "open": [ "<question>" ],
     "evidence": [ "<command, and what it showed>" ],
     "commits": [ { "subject": "", "body": "", "sha": "" } ],
     "pr": { "url": "", "title": "", "body": "" },
     "todo": [ { "text": "<step>", "status": "pending" } ],
     "waiting_on": null, "ci_rounds": 0,
     "written": "<RFC 3339>", "phase_since": "<RFC 3339>" }
   ```

   Phases: `assess-split`, `frame`, `implement`, `verify`, `await-review`
   (LAND), `journal`, `done`, plus `handed-off` (the work lives in aspects) and
   `await-turn` (an aspect framed and waiting in the queue). `models` absent
   means the sync has not run; `[]` means no model, or I declined to start one.
   `decision.verdict` is `null` until LAND, then `kept` or `overruled`.
   `written` moves at every write, `phase_since` only when `phase` changes.

   **Migrate an old record**, saying so in one line: `plan` and `context`
   become `frame`; `delta`, `comments`, `standards`, `pr` and `ci` become
   `verify`, resuming at the first step whose output is missing; `review` and
   `await-review` with no PR become `verify` at its commit step; an
   `await-hmml-review` or `revise` becomes `implement`. `no_hmml`,
   `resume_deep`, `hmml_unit(s)`, `rounds`, `size_budget`, `context_gaps`,
   `is_subtask`, `subtasks` and any key an unattended run left (`auto`,
   `merge`, `front_load`, `answered`, `replan`, `model`, `acceptance_result`)
   are dropped; a `context_questions` list becomes the one entry of
   `context_rounds`. A record past `frame` with no `split` gets
   `{"outcome": "none", "reason": "task already in flight"}`, one with no
   `models` gets `[]`, one with no `interface` is not sent back to ask one.

4. **Phase**, in this precedence: a `queue.json` in the task's notes dir whose
   `phase` is not `done` (**Phase `queue`**); `phase: assess-split` unless
   `is_aspect`, `no_split` or `split` skips it; an explicit phase argument
   (`context` re-opens FRAME's business rounds); `await-turn`; the recorded
   `phase`; else inferred from the artifacts, saying what you inferred — no
   commits and a clean tree → `frame`; uncommitted changes or unpushed
   commits → `implement`; a draft PR → `verify`; a PR ready for review →
   `await-review`; a merged or closed one → `journal`. Artifacts that disagree
   with the record win; say so and correct the record.

   **`phase: handed-off` is terminal.** Run `hwt aspect list` and print each
   aspect's state, live PR state, outcome, its `open_items` with no `issue`, and
   `hwt aspect start <name>` beside each still `open`. Then run `hwt done`: a
   refusal only means the task is still waiting, and it needs no confirmation,
   because the aspects are the whole of this task. Implement nothing here. A
   status question or a message from an aspect is answered by running
   `hwt aspect list` again, never from what this session saw earlier.

5. **Flags:** `--no-context` skips FRAME's business rounds (the model sync, the
   interface round and the prediction still run). `--no-split` skips
   `assess-split`. Record each in the state file.

6. **Rehydrate** before any phase but a fresh `frame`: the state file, the plan
   file, `business-context.md`, the slot files, `git status --short` /
   `git diff`. Say in two lines what the task is doing and where it stopped.

Announce `{project, topic, task, brief_source, phase}` in one line, then run.

**Live state** — `hdash` and `htab` show `phase`, `todo` and `waiting_on`. At
the plan, seed `todo` from its steps, all `pending`; exactly one is `active`
while work is under way; items only change status (`active`, `done`,
`dropped`), and a step found on the way is inserted where it runs.
`waiting_on` names what I decide or do at every stop, and is `null` again when
work resumes.

______________________________________________________________________

## Phase `assess-split` → GATE S (once per task)

Before any framing, ask once whether this is one piece of work or several that
each want their own worktree, branch, PR and tab. A piece cut off is **an
aspect** (part of this task, worked in a tab now or later, before `hwt done`)
or **a task** for later (`/issue-create`, its own card). There is no third.

1. **Branch already holds work** (`git status --short`, commits ahead of
   `origin/<default>`) → `split: {"outcome": "none", "reason": "task already in
   flight"}`, one line, `frame`. Commits never move between branches.
2. **Read the whole task**; from a bare description also run `journal:resume`.
3. **Draft the cut as deliverables** — the order in which a player or a caller
   gains capability — before looking at the code layout.
4. **Test each candidate against the Task shaping rules** in
   `~/.claude-hobby/CLAUDE.md`, stating each failure and its re-cut: a layer
   becomes a vertical slice; an open question becomes its own item (a research
   aspect when its answer is a file); state to remember is pulled into the
   piece or made an aspect that exists now. Give each survivor its home.
5. **Check the set**: every piece stands alone (rule 3), and nothing is left to
   remember once all have merged (rule 5). Name files two pieces share.
6. **Fewer than two survivors** → `split: {"outcome": "none"}`, one line,
   `frame`. This is the expected answer; never manufacture a split.

**GATE S — a stop**, `phase: assess-split` kept. Print the end state in one or
two sentences; a table of pieces (name, aspect `code`/`research` `now`/`later`
with a base when not the default branch, or task; the queue position of each
code aspect worked now; the user-visible behaviour; the done-when; the files it
owns; any `enabling` label with what it unlocks); the rejected candidates with
the rule each failed; the two set checks, `pass` or the failing pair; the exact
commands approval will run; and *"Edit, merge or drop any piece, then say
continue and I'll create them. Say `no split` and I'll carry on as one task."*

## Phase `handed-off` — on my go at GATE S

1. Per aspect: `nu -c "use ~/.config/nushell/hwt.nu *; hwt aspect new <name> --kind <kind> --goal '<one line>' [--base <branch>]"`,
   then overwrite `aspects/<name>/brief.md` in the shape `/aspect` step 6 gives
   (goal, done when, why the task needs it, already known, where to look, out
   of scope), for a session with no memory of this one.
2. Per task: `/issue-create`, naming this task in its context. One that waits
   on an aspect gets
   `nu -c "use ~/.config/nushell/hwt.nu *; hwt block --reason 'waits on aspect <name> of <this task>' --task <t> --project <p>"`
   and `<p>/<t>` in that aspect's `blocks` in `aspect.json`.
3. `split: {"outcome": "split", …}`, `phase: handed-off`, write the state.
4. `journal:write` once: the decomposition, why each cut fell where it did,
   and the rejected candidates. `## Current State` says to read
   `hwt aspect list`.
5. With code aspects worked now, write `queue.json` (**Phase `queue`**) first;
   then `nu -c "use ~/.config/nushell/hwt.nu *; hwt aspect start <name>"` for
   every aspect worked now. A rebase conflict is aborted: stop and tell me.
   Print each aspect with its kind, queue place and whether its tab is open,
   each task filed, and that every code tab frames now and implements in turn.

This task implements nothing. With no code aspect worked now, end the turn;
otherwise go on to **Phase `queue`**.

## Phase `queue` — every code aspect frames first, then implements in turn

Every queued code aspect runs FRAME as soon as its tab opens, then waits; each
implements only once the one before it has merged, on a base that already holds
it (`drop_auto_mode`, `## intent`, `## questions-first`). Entered from
`handed-off`, or by `queue [<name>...]` over aspects added with `/aspect` (else
every code aspect still `open`, by `created`). Research aspects are never
queued.

`queue.json` in the task's notes dir, written at every change:

```json
{ "phase": "run|done",
  "aspects": [ { "name": "", "status": "waiting|running|done", "pr": "" } ],
  "written": "<RFC 3339>" }
```

Only this session moves an aspect to `running` (`## queue-driver`). For the
one that is `running`:

1. Wait, in the background (`run_in_background: true`):
   `until jaq -e '.state == "done" or .state == "closed"' <aspect notes dir>/aspect.json >/dev/null; do sleep 30; done`,
   and end the turn. A resumed session with `phase: run` starts the same wait.
   Never read the aspect's code, plan or diff.
2. On its exit: `status: done`, `pr` from `aspect.json`; set the next
   `waiting` one `running` and write `queue.json` before anything else.
3. Find its session with `ListAgents` (its name starts with the aspect's name,
   non-alphanumerics as `-`) and `SendMessage`: `your turn in the <task> aspect
   queue: rebase and implement (/task:build, phase await-turn)`. None listed →
   `waiting_on: start aspect <name> in its tab`, one line, back to 1.

A message from an aspect meanwhile is the `/task:aspect finish` notice; the
wait already sees it. When every aspect is `done`: `phase: done`, one line per
aspect with its PR, then go on as the task's `phase` says.

## Phase `await-turn` — an aspect waiting for its place in the queue

An aspect in its task's `queue.json` ends FRAME here when its status is not
`running`: record `planned_at` (`git rev-parse HEAD`), `phase: await-turn`,
`waiting_on: waiting for <the aspect before it>`, one line, end the turn.
Already `running` → record `planned_at` and go on to `implement`.

Resumed and `running`:

1. `nu -c "use ~/.config/nushell/hwt.nu *; hwt aspect start <name> --no-tab --rebase"`.
   A conflict is aborted: print it, set `waiting_on`, stop.
2. **Replan when the base moved** (`HEAD` ≠ `planned_at`, `## stale-plan`):
   read `git log --stat <planned_at>..HEAD`, take the answers in
   `business-context.md` as given now, write a new dated plan (the earlier one
   stays), print the steps added, dropped or changed and record them in its
   Open Questions; reseed `todo`, update `plan` and `planned_at`. A landed
   commit that touches a model's `paths` reopens that model's prediction for
   the slots it touches: a stop, as in **Component models**. Nothing moved →
   one line.
3. `waiting_on: null`, `phase: implement`.

______________________________________________________________________

## Phase `frame` — FRAME, sitting 1

Everything that needs me before code, in this order. Each numbered stop sets
`waiting_on` and ends the turn; a resume finds its place from the state file
(`models` absent → sync; `context_recorded` null → rounds; `interface` absent →
interface; a model not `predicted` → prediction).

1. **Prior art.** `gh pr list --search "<keywords>" --state all` on the target
   repo and `rg -il "<keywords>" ~/fun_repos/hobby-mimisbrunnr/notes/<project>/*/*/issue.md`.
   An open PR or active issue covering this work → stop and ask. Record
   `prior_art`.
2. **Standards.** With a `structure.hstruct` in the target repo, read it and
   run `hobby-struct-parser <repo>`; one line per standard the change is likely
   to move, and per `review:` standard whose subject it touches. None → skip
   silently.
3. **Done-when.** One observation: what I do, and what I then see. Copied from
   the brief or `issue.md` when they state one; otherwise asked open in the
   first business round.
4. **Model sync** — see **Component models**. Skipped with `models: []` when
   the done-when promises no behaviour change. **Then the `/clear` stop**
   (`## clear-after-sync`): `waiting_on: /clear, then /task:build`, print
   *"The model is synced. `/clear`, then `/task:build` — FRAME continues with
   the questions."* and end the turn.
5. **Business rounds** (skipped with `--no-context`). Read the brief,
   `issue.md` and the notes first, and ask nothing they answer. Ask what only I
   can tell, in rounds of one to three questions on one theme, the first round
   holding what decides whether other questions exist (scope, the decision the
   rest hang off, the done-when). Each question is anchored to something named,
   about the system, one question (never two joined by *and*), with a
   `what I found:` line or an explicit blank. A fact is asked open, with no
   draft; a choice only when it turns on a preference of mine or a trade-off I
   own, as lettered options with their cost plus *"or another shape"* — every
   other choice is yours (rule 1). Each round is a stop: append it to
   `context_rounds`, `waiting_on: answer FRAME round <n>`, and print *"Answer in
   your own words — `N: skip` is a real answer. Say `plan` to stop asking."*

   **Answers** go verbatim into `business-context.md` (create it with front
   matter `title: "{task} — business context"`, today's `created`, tag
   `context`), one `## <handle>` per answer, `Q:` line first. A skip is
   recorded as `skipped — no context to give`; an earlier block is never
   edited. Then derive the next round: drop what an answer settled, ask again
   what it reshaped, answer what it asked back, look up what it handed to you,
   and ask which reading when it is ambiguous. Nothing left, or `plan` → set
   `context_recorded` and go on.
6. **Interface round.** In scope: the `pub` items of a library crate, an API
   between modules or crates, a format another tool reads (a file like
   `task.json`, a CLI subcommand or flag, a socket command, an environment
   variable); a binary's internals are not. None → `interface: {"form":
   "none"}`, one line. Otherwise name the form, with *"say `switch` for the
   other form"*: **`surface`** when the change creates a crate, module or
   format or reshapes a public surface — one round per module or format, every
   item a numbered line in the language's syntax marked `+`/`-`/`~`
   (`old → new`), with lettered options where there is a real choice;
   **`decisions`** when it only adds to a surface that keeps its shape — the
   choices only. I answer by number; unmentioned items stand; `plan` accepts
   the rest. Answers go to `business-context.md` under `## interface-<module>`,
   the applied surface to `interface.agreed`. Each round is a stop
   (`waiting_on: answer FRAME interface round <module>`).
7. **Prediction** — see **Component models**. A stop.
8. **Plan.** One short file,
   `plan-{YYYY-MM-DD}-{slug}.md` in the notes dir, in the plan format of
   `~/.claude-hobby/CLAUDE.md`: steps in working order, one line each, naming
   files, citing the `business-context.md` handle a step honours and the agreed
   interface item it builds. A new file per planning session. Record `plan`,
   seed `todo`, print the frame:

   ```
   done when  <observation>
   models     none | <component>: <n> synced, <n> predicted
   interface  none | <n> items agreed
   plan       <file>
   ```

   Then `implement` in the same turn — in a queued aspect, **Phase
   `await-turn`**.

## Component models

**Why:** reading a diff and approving it is recognition, and I forget how a
component works days later (`## problem`). Writing how it works in my own
words, predicting the change, then comparing with the code is what makes it
last; the model keeps it across tasks (`## proposal`, `## engineering-base`).

- **Where:** `~/fun_repos/hobby-mimisbrunnr/notes/<project>/models/<component>.md`,
  one per concept (water simulation, terrain rendering), not per directory
  (`## component`, `## storage-constraints`). Front matter `title`, `created`,
  `tags: [model]`, `paths:` (repo-relative files and directories, no globs) and
  `as_of:` (the default-branch commit it was last true for). Sections:
  `purpose` (a few lines of prose), `entry points`, `data`,
  `rules — <area>`, `invariants`, `adjacent`, `out` (names only).
- **A slot** is one line `- <trigger> → <behaviour>` under its section. The
  trigger uses words from the component's outside — a command and its caller,
  a field, a condition within the area, a neighbour and what it shares — never
  a function or step name the model does not already use. `?` is a valid
  behaviour.
- **Find it:** the model whose `paths` cover the files the brief points at.
  None → ask once, in one line, whether to start one (`## no-modelled-component`);
  no → `models: []`. A new or empty model starts with one question alone:
  *"What is `<component>` for, in a few lines of your own?"*, written verbatim
  to `purpose`.
- **Sync (FRAME step 4, a stop):** show `git log --oneline <as_of>..origin/<default> -- <paths>`
  and any path that no longer exists. Pick 3–5 slots the change will touch —
  existing lines, or a new slot in the right section — never the whole model.
  Write them to `model-<component>.md` in the notes dir (front matter
  `component`, `based_on` = the model's `as_of`): purpose on top, each slot
  under its section heading as `- <trigger> → now: ? · after: ?`. Print that
  file (not the model's lines, not the code, not a guess) and ask: *"Write
  what each does today, in your own words. `?` is a real answer."* My answers
  go into `now:` verbatim. Then read the code behind each: a match is
  confirmed with its `file:line`; a mismatch or `?` gets one question about
  the code at `file:line`, never the answer — one more stop — and my reply
  replaces the `now`. Record the entry in `models` with `synced: true`.
- **Prediction (FRAME step 7, a stop):** print the slot file with my `now`
  lines, plus a new `- <trigger>` for behaviour the change adds (five at most
  per component), and ask: *"Write what each will do after this change. `?` is
  a real answer; `same` keeps the now line."* Answers go into `after:`
  verbatim; `predicted: true`.
- **Compare at LAND** (below); verdicts to `model-comparison.md`.
- **Fold (in `journal`, once merged):** copy each slot into the model as
  `- <trigger> → <behaviour>` under its section — my `after`, or `now` when it
  is `same`, never a word of yours — replacing the line with the same trigger.
  Add touched files missing from `paths`, set `as_of` to the merge commit,
  `folded: true`. Another task folded since `based_on`: fold onto the file as
  it is, and where both changed a line keep the newer and list the older in
  the journal.

______________________________________________________________________

## Phase `implement` — no stops

Work from the plan and keep `todo` moving. A design choice the frame did not
settle → rule 1: take the option you would defend and append
`{choice, over, why, verdict: null}` to `decisions`. An agreed interface item
that does not survive the code is changed, and recorded in
`interface.deviations` (item, change, what forced it), as is an in-scope item
the round did not show.

Write comments to the rule in `~/.claude-hobby/CLAUDE.md` as you go — a module
header, and a public element's comment only where it tells the caller what the
signature does not.

## Phase `verify` — no stops

In order, recording each result in `evidence`:

1. **Run it.** The app or the affected flow end to end, and the repo's own test
   command. An exit code is not a result: check the output a user would see.
2. **CI locally.** For every job in `.github/workflows/*.y{a,}ml` triggered by
   `pull_request` or `push`, its `run:` steps in order from the worktree root,
   with the job's `env:` and each step's `working-directory:`; a matrix once.
   Skip `uses:` steps and steps needing `secrets.`, `services:` or another OS,
   and list them at LAND. A failing step is fixed like a failing test.
3. **Comments.** `/comment-pass` over the branch diff. Keep its shape-decision
   notes (their home is the commit message) and what it declined, for LAND.
4. **Standards.** With a `structure.hstruct`, `/structure`: slack → ratchet,
   the tightened budget joins the diff; exceeded → fix what this change added
   (`--detail`) and re-run; not fixable → a regression for LAND, never a raised
   budget. A `review:` standard whose subject the change touches is listed for
   LAND.
5. **Commit.** The task branch only. Commit messages follow
   `~/.claude-hobby/CLAUDE.md` — terse, a record of the decisions, sourced by
   rule 5; a missing why is `why: ?`. Record `commits` with their `sha`.
6. **Draft PR.** `git push -u origin HEAD`, then
   `gh pr create --draft --title '<title>' --body '<body>'` against the default
   branch (in an aspect `--base <the base>`). The PR rule: a title in the
   commit-subject shape; **What do we change** and **Why do we change**, one or
   two sentences each; **How can you test it by hand**, ordered bullets from
   what step 1 ran, the last saying what I should see. No other section, no
   empty one. Record `pr`. The `track-pr` hook writes `prs.json`; if it did not
   fire, append the URL yourself (never its state). **In an aspect** the hook
   does not fire: set `aspect.json` `state: pr` and `pr`, and for each
   `<p>/<t>` in its `blocks` run
   `nu -c "use ~/.config/nushell/hwt.nu *; hwt block --pr <url> --task <t> --project <p>"`.
7. **CI on the PR.** `gh pr checks <url> --watch --interval 30` (Bash
   `timeout: 600000`, at most four calls; then a stop, `checks still pending`).
   `no checks reported` with workflows present: `gh run list --commit <sha>` —
   a run listed means watch again, none means green. A failure, read with
   `gh run view <id> --log-failed`, is one of:
   - **the diff's own** → repair, run the step locally, `/comment-pass` over
     the repair, fold it into the commit that owns it, push with lease;
   - **the runner died** → `gh run rerun --failed <id>`;
   - **the base is red there too** (`gh run list --branch <base> --workflow <w> --limit 1 --json conclusion`)
     → a stop, `not mine`;
   - **a pin no longer resolves** → a stop, `decision`.

   A repair or rerun increments `ci_rounds`; at 3, the next failure is a stop.
   A stop prints the PR, the case, the check and at most three log lines.

Green → LAND.

______________________________________________________________________

## Phase `await-review` — LAND, sitting 2, on the draft PR

A stop, printed again after every change I ask for. Short enough to clear in a
gap; I zoom in on request. `waiting_on: LAND — <pr url>`.

**Printed every time:**

- the PR link and CI state;
- **what changes**, two or three sentences, for a user, not in files;
- **my prediction vs the code**, per slot: trigger, my `after`, what the code
  does in one line at `file:line`, marked `match`, `mismatch` or `?`; for a
  mismatch or `?`, one question about the code, never the answer. Written to
  `model-comparison.md` as the same table. `models` empty → `no model`;
- **choices taken in implement**: each `decisions` entry (`choice` over
  `over`, because `why`), or `none`;
- **interface deviations**, one line each, or `none` (left out with no
  `interface` or form `none`);
- **evidence** in one line, plus the CI steps skipped locally;
- **what needs my decision**, only that: each mismatch or `?` slot (`code` =
  back to implement, `model` = I rewrite the slot), each choice (`kept` /
  `overruled`), a standards regression and what you tried, a touched `review:`
  standard, what `/comment-pass` declined, every `why: ?`, every `open` item.
  None → `nothing to decide`;
- the commit subjects;
- *"Zoom: `design`, `diff`, `messages`, `delta`. Say `approve`, or tell me what
  to change."*

**Zooms**, each printed then the turn ends again: `design` — per module
touched, its header and every public signature added, changed or removed, and
whether it is agreed, a deviation or out of the round's scope, plus the
standards budgets before and after; `diff` — the files, one line each, then
the part I name; `messages` — every commit message and the PR body with the
source of each why and the shape-decision notes; `delta` —
`/hmml-extract --against <merge-base with origin/<base>>` writes
`delta-<branch>.hmml` into the notes dir, record `hmml_delta`, show it.

**After my answer:** a slot I rewrite replaces its `after` verbatim, and the
verdict goes into `model-comparison.md` with my words; a choice's verdict goes
into `decisions`. A change I ask for runs implement and verify again, folded
into the commit that owns it (a new commit only when none does), pushed with
lease, and LAND is printed again. A message edit is a `--fixup=reword:<sha>`.
On `approve`: `phase: journal`. With self-merge permission (rule 3):
`gh pr ready <url>`, then `gh pr merge <url> --rebase` once green — never
`--admin` — recorded in `evidence`; a refusal is a stop.

## Phase `journal`

**Done means merged.** Wait in the background (`run_in_background: true`):
`until [ "$(gh pr view <url> --json state -q .state)" != OPEN ]; do sleep 30; done; gh pr view <url> --json state -q .state`,
with `waiting_on: mark ready and merge <url>`, and end the turn; a respawned tab
starts the same wait. `MERGED` → clear `waiting_on` and go on. `CLOSED` →
print it and stop. A change pushed to the default branch on my word has no PR
to wait for.

1. **Fold** every `models` entry (**Component models**).
2. `journal:write` — goal, what changed, evidence, open items, and the slots
   my prediction got wrong.
3. **In an aspect**, `/task:aspect finish`.
4. `phase: done`. Marking the task done is mine: `hwt done` refuses while a PR
   of the task is open or none has merged, and `hwt done --dropped` records one
   that will not be done. Print one line: task, PR, anything still open.

______________________________________________________________________

## Scope

- A sub-skill's clarifying question is surfaced to me, never answered for me.
- **One branch.** Work found on the way that is part of this task but outside
  this branch is an aspect (`/aspect`, now or later); work that is not part of
  this task is a task for later (`/issue-create`).
