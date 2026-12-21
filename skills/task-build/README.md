# Build Task

| Field        | Value                                                                  |
| ------------ | ---------------------------------------------------------------------- |
| Type         | skill                                                                  |
| Install path | `~/.claude-hobby/commands/task-build.md` → `/task-build`               |
| Owner        | @julianbieber                                                          |
| Dependencies | `journal-resume`, `hmml-extract`, `comment-pass`, `structure`, `journal-write`, `task-aspect`; nushell `hwt aspect`; `gh` |
| Status       | experimental                                                           |
| Supersedes   | `dev-flow`                                                             |

## Description

The whole task as one pipeline with a recorded stage, taking my attention in
two sittings. Asks once whether this is really one task (GATE S). **FRAME**
talks me through the touched component until my model of it is right, collects the business
context only I have and the interface the change exposes, and takes my
prediction of what the change will do. Implement and verify then run without
stopping — test, the repo's CI locally, `/comment-pass`, `/structure`, commits,
a **draft** PR and its CI to green. **LAND** compares my prediction with the
code on that PR. Once I have merged it, my edited copy becomes the component
model and the journal is written.

## Two sittings, because a task waits on me mid-task

The gates were where a task waited: a question that reached me while I was on
another task sat until I got back. So everything that needs me before code is
asked in one sitting (FRAME), everything after in one more (LAND), and the
stretch between them does not stop. A design choice made in implement is taken
and recorded in `decisions`, and LAND puts the list to me to keep or overrule;
a question only I can answer is asked once and otherwise parked in `open`.
This is the shape of the work flow's rewrite, copied whole
(`notes/hobby-tooling/llm_workflow/understanding/business-context.md`,
`## copy-work-approach`, `## rewrite-scope`).

LAND reads the final state: verify commits, opens a draft PR and tracks its CI
to green first (`## pr-before-gate-2`). A change I ask for at LAND is folded
into the commit that owns it and pushed with lease, so the PR's history stays
the commits I approved. The PR is a draft until I mark it ready, and the merge
is mine.

## My component models, written by me

Building out tasks without friction left no lasting learning (`## problem`):
reading a diff and approving it is recognition, and how a component worked was
gone days later. Before LLMs this learning came from falling over my own
mistakes, which now barely show (`## engineering-base`).

So each component — a concept such as water simulation, not a directory
(`## component`) — has a model in `notes/<project>/models/<component>.md`
that only I write (`## proposal`). It lives in the notes because a repo I do
not own cannot hold it, and it describes the default branch only, so a task
still open never conflates main with its branch (`## storage-constraints`).

It is about a page of prose, under headings I choose. `data` links the structs
that matter, so `gd` in Helix jumps to the declaration (`path_lsp` finds
`file.rs#Name` by name, so the link outlives a moved line), and `adjacent` links
the neighbouring models.

A task touches it in three places:

- **sync**, first in FRAME: the file is created if there is none, its full path
  is printed, and I ask about the parts I am least sure of. I edit the page when
  I understand them, and am told plainly which sentence the code contradicts.
  Then a `/clear` stop (`## clear-after-sync`), so the questions start from the
  synced model rather than the conversation that produced it;
- **prediction**, last in FRAME, before any code: I adjust a copy of the page to
  what will be true after the change (`## expectation-before-delta`), and the
  diff is the prediction;
- **comparison** at LAND: each passage I changed against the code, my verdict
  (the code goes back, or I edit the copy) in `model-comparison.md`;

and once merged, the copy becomes the model and `as_of` moves to the merge
commit (`## fold-on-merge`). With no model for what a task touches, FRAME asks
once whether to start one (`## no-modelled-component`).

**It is a conversation I lead, not a form.** The first version, copied from the
work flow, was a list of `<trigger> → now: ? · after: ?` lines with the answer
withheld on a mismatch. The lines were hard to read and to write and the
withholding read as a quiz
(`notes/hobby-tooling/llm_workflow/understanding_document/business-context.md`,
`## prose-not-slots`, `## discussion-not-quiz`). The agent does not open with an
explanation either: it answers what I ask (`## my-questions-lead`). It never
drafts the page, because writing it is the part that makes it last.

## The delta is a zoom at LAND

The pipeline used to extract a baseline, annotate the intended change on top of
it, review that at GATE 1, and have `hmml-translate` implement the markers.
Reviewing that plan and then the real diff was a double review, and the plan
drifted from what was built — "reviewing the version that works seems more
productive than the double review from before". So only facts and the
interface are settled before code, and the change is read back from the diff:
`/hmml-extract --against <merge-base>` writes one `delta-<branch>.hmml`, the
touched units' walks with each changed step marked `+` / `-` / `~` and linked
to the diff. It is derived, never edited, and since the comparison with my
prediction now leads LAND, it is produced on the `delta` zoom rather than on
every run.

## A plan file and a live todo list

With no spec review, implement works from a short `plan-<date>-<slug>.md` in the
notes, written at the end of FRAME, and its steps seed `todo` in
`build-task.json`. `todo` and `waiting_on` are the hobby half of work's `flow`
record: `hdash` shows them on the task's card, so where a session is can be read
without opening it. Work's aspects did not come over as they were — a second
PR here is a code aspect, decided at GATE S or added later with `/aspect`.

## The questions come before the code, not after it

A comment pass that quizzes the author line by line after the code is written
asks for a judgment about code they did not author, at a point where the only
honest answer is often "you tell me". So the questions moved to FRAME: they are
derived from the goal read against what the code does today, before anything is
designed.

The answers are recorded verbatim in `business-context.md` in the task notes,
and that file is then the only text — besides a fact verified in the code — that
any later phase may take a *why* from. It reaches the plan, the code and the
commit messages. It no longer reaches comments: a comment says what a public
item does for its caller, which the code itself verifies, and taking reasons
into comments was what put the conversation into the code
(`notes/hobby-tooling/skills/review_too_strict/business-context.md`
`## intent-comments`).

That is the same three-source rule the commit-message policy in
`~/.claude-hobby/CLAUDE.md` already states — my prompts, what we settled, or a
verified fact — with the first two finally written down somewhere a later
session can read them.

## FRAME is asked in rounds

The questions used to come as one numbered batch of up to seven, and the
answers kept saying it was the wrong shape: they build on each other
(`notes/hobby-tooling/llm_workflow/questions/business-context.md`,
`## interactive`). Across the 129 `business-context.md` files written that way,
an answer reads *"depends on the result from q1"* or *"for the first
question"*; about fifteen come back as a question (*"I dont understand the
question?"*, *"what is the cost of supporting both…?"*); eight hand the question
back as research (*"check how bevy loads them"*); and ambiguous ones were
settled as the model's defaults at the end. A batch can record none of those
except verbatim, and then plans around them.

So FRAME's business questions are small themed rounds with no cap (`## round-shape`): the first
round holds what decides whether other questions exist, and each later round is
derived from the recorded answers — what an answer settled is dropped, a
counter-question is answered, a handed-back question is researched, an
ambiguity is asked about. It ends when nothing is left that the code, the notes
or research cannot settle.

Two rules came from the same records. The **done-when** is asked in the first
round whenever the issue does not state it: it was asked ad hoc in 31 of the
129 tasks, and Task shaping rule 2 wants it before the work starts. And a
**choice between shapes** is asked as lettered options with their costs, while
a fact only I hold stays an open question: the option questions were the ones
answered in a word (*"option a"*, *"B and C have priority"*), and the abstract
open ones over design choices (*"what constrains how the atlas is built?"*) the
ones that drew blanks.

## The interface is asked at FRAME, not shown at LAND

With design left to `implement`, the interface a change exposed reached me only
at the end, built. In `watery_terrain/lib/init` the public API was handed over
open (`## setup-api`: *"should think about what the public API should look
like"*), and `WateryTerrainPlugin { active: S }` and the `SpawnWateryTerrain`
command were first seen in the `design` zoom. What made correcting that not
worth it was volume, not any one choice: *"too many small decisions that I
disagreed with that by themselfs are not bad but in total felt overwhelming"*
(`more_implementation_steering` `## why-gave-up`).

So FRAME has an **interface round** (`## where-interface`): the surface
the change will expose — `pub` items of library crates, APIs between modules or
crates, formats other tools read (`## interface-scope`) — asked before the plan,
while each choice is still a line to edit. It is the one part of the design
settled up front, and it is not the dropped GATE 1: no spec, no baseline, only
signatures, answered by number.

Two forms, picked by a rule and named so I can `switch` (`## interface-form`,
`## interface-form-choice`): the **whole surface**, one round per module, when
the change creates or reshapes one, and **decision points only** when it adds to
a surface that keeps its shape. `--no-context` skips the business rounds and
keeps this one.

The agreed surface is recorded in `build-task.json`. When the implementation
cannot keep an agreed signature, it changes it without stopping and records the
deviation, and LAND lists every one (`## interface-deviation`) — so the
corrections left for after the fact are the few the code forced, each with its
reason.

## Aspects, tasks and this pipeline are three different cuts

`assess-split` runs once, first, before any planning, and ends at a hard gate.
A piece cut off is an **aspect** when it is part of this task — worked in a tab
of this task's session, now or later, and finished before the task is — and a
**task** when it is work for some later point, with its own card and no tab.
Both are judged by the five Task shaping rules in `~/.claude-hobby/CLAUDE.md`.
This pipeline is one branch: everything it does lands as one change.

A code aspect is cut from the current tip of its base when it is started, not
when it is added, and its PR goes to that base. Commits never move between
branches, so a task whose branch already holds work is not split at the gate;
work found later is added with `/aspect`. A code aspect runs this same pipeline
in its own worktree, with `is_aspect` skipping the split — an aspect does not
split again.

Most tasks are one task, and the phase is expected to say so in a line.

## Code aspects worked now ask first, then implement in turn

Several code aspects started at once each stopped at their own FRAME and
LAND, in whichever tab got there first, so the planning was spread over the
whole run. The `queue` phase keeps every aspect a regular `/task-build` run in
its own tab, both sittings included, and changes only when the implementation starts:
every tab opens at once, runs FRAME and writes its plan, then waits in
`await-turn`; the task's session starts the next one's implementation once the
one before it has merged, so it rebases onto a base that already holds it.

Decided in `notes/hobby-tooling/llm_workflow/drop_auto_mode/business-context.md`:
nothing unattended — every run is `/task-build` with its gates (`## intent`);
the aspect's own session asks, then stops (`## questions-first`); the task's
session wakes the next aspect (`## queue-driver`); a stale plan is replanned
from the recorded answers as if given now, and what changed is printed
(`## stale-plan`); a merge stays mine unless I say in the tab that the PR may
merge once green (`## self-merge-permission`). Entry from GATE S and from
`/task-build queue` and research aspects in parallel tabs carry over from
`llm_workflow/aspect_order` (`## entry-point`, `## research-aspects`).

`queue.json` in the task's notes dir is the queue's whole state. Only the
task's session moves an aspect to `running`, and writes that before it sends
the `turn` mail, so a tab restarted after that point picks its turn up by itself.

## Where the standards fit

A repo's `structure.hstruct` states the code quality standards it holds itself to
and a budget for how far the code currently is from each. The pipeline touches it
at both ends, and the plan-time read is the valuable one: *"this adds a module
importing eight others and the standard says six"* is a design choice at FRAME
and rework at LAND.

In `verify` the change has either improved a number — ratchet it, and
the tightened budget lands in the same diff that earned it — or moved away from
one, in which case the pipeline tries to fix it and reports a regression it
cannot.

**A budget is never raised by the pipeline.** Crossing one deliberately is a hand
edit, because it puts a line in the diff saying this project got further from its
own standard, and the PR body then has to say why. A machine widening a standard
so its own change fits is the failure the whole format exists to prevent.

A repo with no `structure.hstruct` skips both touchpoints silently. Most have
none, and a task is not the place to argue for one.

**Nothing reviews the code but me.** The derived delta is something for me to
read, `/comment-pass` enforces the comment rule, and `/structure` counts the
repo against the standards it already states. That is the whole of the
automation around the change, and none of it forms an opinion about it: one
describes, one enforces a written rule and one counts.
There is no lens pass over the diff: reading the change is the job LAND exists
for, and a machine critique printed alongside it would be something to wade
through on the way to the diff rather than a shortcut to it. (An earlier draft
carried one, transplanted from the work `dev-flow`, where `complete-review` fans
six review skills over the diff. That is a work-context habit and it does not
belong here.)

**LAND is layered.** It prints an overview — what changes for a user, my
prediction against the code, the choices taken in implement, a line of
evidence, what needs a decision, the commit subjects — and `design`, `diff`,
`messages` and `delta` zoom in. I want to follow a change at different levels,
sometimes only the high level and sometimes the program design more closely
(`review_too_strict` `## intent-understanding`).

## Stages

| phase | runs | ends |
|---|---|---|
| `assess-split` | precondition check, the cut tested against the shaping rules | GATE S |
| `handed-off` | `hwt aspect new` per approved aspect, `/issue-create` per task, `journal-write`, every aspect worked now started in its tab | terminal, or `queue` |
| `queue` | waits on each queued code aspect's merge, then tells the next one it is its turn (`queue.json`) | runs to the last merge |
| `await-turn` | in an aspect: waits for its turn, then rebases and replans if the base moved | falls through to `implement` |
| `frame` | prior art, the repo's standards, the model sync, `/clear`, business rounds, the interface round, the prediction, the plan | a stop per round, then falls through |
| `implement` | the change from the plan; choices recorded in `decisions` | falls through |
| `verify` | run + test, the repo's CI locally, `/comment-pass`, `/structure`, commits, draft PR, its CI to green | falls through, or stops when CI is blocked |
| `await-review` | LAND: prediction vs code, choices, what needs deciding; `design`, `diff`, `messages`, `delta` zoom in | `approve` |
| `journal` | waits for the merge, folds the models, `journal-write`; a closed PR stops it | `done` |

State lives in `build-task.json` in the task's notes dir, beside the plan, the
model copies and `model-comparison.md`. Older records are migrated to these
phases on the next run.

## Installation

```bash
just install-skills
```

Removing `skills/dev-flow/` is enough to retire `/dev-flow` — `install-skills`
prunes stale symlinks on the next run.

## Usage

```
/task-build "make the spawner respect the wave budget"
/task-build --issue
/task-build --notes
/task-build implement
/task-build context          # more business rounds, then back to the phase
/task-build --no-split       # I already know this is one task
```

## Known Limitations

- Comments are checked by `/comment-pass`; commit messages and the PR body are
  written to the rules in `~/.claude-hobby/CLAUDE.md` but nothing verifies them.
- Inferring the starting phase from artifacts is a guess when a task was worked on
  outside the pipeline.

## It commits before LAND, and never the notes

Verify commits on the task branch and opens a draft PR, so LAND reads exactly
what will merge, with CI already green. The notes repo is never committed —
`hwt sync` carries it. Nothing goes to the default branch except through a
PR, unless I say otherwise in chat.
