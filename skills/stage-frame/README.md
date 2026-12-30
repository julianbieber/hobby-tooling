# Stage: frame

| Field        | Value |
| ------------ | ----- |
| Type         | skill |
| Install path | `~/.claude-hobby/commands/stage-frame.md` → `/stage-frame` |
| Owner        | @julianbieber |
| Dependencies | `hobby-struct-parser`, `gh`; the `hwt` MCP server |
| Status       | experimental |

## Description

My first sitting on a code aspect: everything that needs me before any code.
The done-when, the business context only I hold, the interface the change
exposes, and last my own page on how the touched part works now and what will
be true afterwards.

## The questions come before the code, not after it

A pass that quizzes the author after the code is written asks for a judgment
about code they did not author. So the questions are derived from the goal
read against what the code does today, before anything is designed. The
answers are recorded verbatim in the task's `business-context.md`, and that
file is then the only text — besides a fact verified in the code — that a
later stage may take a *why* from. It reaches the plan, the code and the
commit messages, not the comments
(`notes/hobby-tooling/skills/review_too_strict/business-context.md`,
`## intent-comments`).

## Asked in rounds

The questions used to come as one numbered batch, and the answers kept saying
it was the wrong shape: they build on each other
(`notes/hobby-tooling/llm_workflow/questions/business-context.md`,
`## interactive`, `## round-shape`). So they come as small themed rounds with
no cap: the first holds what decides whether other questions exist, and each
later one is derived from the recorded answers. The done-when mostly follows
from the brief without much interpretation, so it is taken from there and
printed for correction; it is asked only when the brief leaves it open. A choice between shapes is asked
as lettered options with their costs; a fact only I hold stays an open
question.

## The interface is asked here, not shown at land

With design left to `implement`, the interface a change exposed reached me
built, and what made correcting it not worth it was volume: *"too many small
decisions that I disagreed with that by themselfs are not bad but in total felt
overwhelming"* (`more_implementation_steering`, `## why-gave-up`). So the
surface the change will expose — `pub` items of library crates, APIs between
modules or crates, formats other tools read — is asked before the plan, while
each choice is still a line to edit (`## where-interface`,
`## interface-scope`, `## interface-form`). The agreed surface is `interface.md`;
what the code then forces is recorded in `decisions.md` and listed at `land`.

## My page, written from the task

Reading a diff and approving it is recognition, and how a part worked was gone
days later (`notes/hobby-tooling/llm_workflow/understanding/business-context.md`,
`## problem`). Writing it down before the code exists and comparing it with
the code afterwards is what makes it last.

`understanding.md` is one page per aspect with two headings, `Now` and
`Afterwards`, and holds what matters for this task
(`notes/hobby-tooling/llm_workflow/composable/business-context.md`,
`## model-from-the-task`, `## understanding-one-page`). It is the last step of
this stage (`## predict-in-frame`). I may dictate it: what I say is written
down as I said it.

The page starts with the sentences of the brief that fit its headings. Starting
empty, it asked me to repeat parts of what I had just written in the brief, and
so I avoided writing it. The seed is copied, not composed: a sentence the agent
made up under `Afterwards` would be compared with the code at `land` as if it
were my prediction.

It replaces the component models, one page per concept in
`notes/<project>/models/`, kept true for the default branch by a sync at the
start of every task and a fold after every merge. Reading up on the whole of a
component is what `hmap` is for. The models already written stay in the notes,
and nothing maintains them.

**It is a conversation I lead, not a form**
(`notes/hobby-tooling/llm_workflow/understanding_document/business-context.md`,
`## discussion-not-quiz`, `## my-questions-lead`): the agent answers what I
ask, and beyond the seed never drafts the page, because writing it is the part
that makes it last.

`Alt i` in a zellij session opens the page of the tab's aspect
(`bin/zj-understanding`).

## Installation

```bash
just install-skills
```
