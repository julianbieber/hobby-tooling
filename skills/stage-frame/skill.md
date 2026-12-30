---
name: stage-frame
description: Stage frame of a code aspect, my first sitting — everything that needs me before any code: the done-when, the business context only I hold, the interface the change exposes, and my own page on how the touched part works now and what will be true afterwards
argument-hint: '[context]'
allowed-tools: Skill, Read, Write, Edit, AskUserQuestion, mcp__hwt__task_here, mcp__hwt__aspect_stage, Bash(hobby-struct-parser:*), Bash(pwd:*), Bash(date:*), Bash(ls:*), Bash(rg:*), Bash(jaq:*), Bash(git status:*), Bash(git log:*), Bash(git diff:*), Bash(git show:*), Bash(gh pr list:*), Bash(gh pr view:*)
---

| | |
|---|---|
| **runs in** | a code aspect, before any code |
| **reads** | the brief, the task's `issue.md` and `business-context.md` |
| **writes** | the task's `business-context.md` (my answers, verbatim); `interface.md` and `understanding.md` in the record dir; `done_when` and `frame` in the record |
| **stops** | every business round, every interface round, the page |
| **next** | `plan` |

Tools named without a server are the `hwt` MCP server's.
`task_here` gives the record dir, the brief and the task's
notes. When the record's `phase` is not `frame`, I asked for this stage by
itself: do what I asked and leave the record's `phase` alone. `context` after
the skill's name re-opens step 4.

Everything is asked here so that nothing has to be asked while the code is
written. Each stop is `aspect_stage(stage: "frame", waiting_on: "<what I answer>")`
and the end of the turn; a later session finds its place from `frame` in the
record (`context` not `done` → step 4; `interface` absent or `open` → step 5;
`page` absent or `open` → step 6).

**Look it up before asking.** What the code, the notes, the docs or an earlier
task can settle is looked up; only what I alone know is asked.

## 1. Prior art

`gh pr list --search "<keywords>" --state all` on the target repo and
`rg -il "<keywords>" ~/fun_repos/hobby-mimisbrunnr/notes/<project>/*/*/issue.md`.
An open PR or an active issue that covers this work → stop and ask.

## 2. Standards

With a `structure.hstruct` in the repo, read it and run
`hobby-struct-parser <repo>`: one line per standard the change is likely to
move, and per `review:` standard whose subject it touches. None → say nothing.

## 3. Done-when

One observation: what I do, and what I then see. Recorded as `done_when`.

Take it from the brief or `issue.md` whenever they state it or it follows from
what they ask for, in their words as far as possible. That is the usual case
and is not a question: print `done when: <observation>` with the first thing
printed at a stop, and I correct it there if it is wrong. Ask it, open, in the
first round only when the text leaves room for observations that would mean
different work.

## 4. Business rounds

Skipped when the record says `no_context`. Ask what only I can tell, in rounds
of one to three questions on one theme; the first round holds what decides
whether other questions exist (scope, the decision the rest hang off, and the
done-when when step 3 could not derive it).

- Each question is anchored to something named, is one question (never two
  joined by *and*), and carries a `what I found:` line or an explicit blank.
- A fact is asked open, with no draft. A choice is asked only when it turns on
  a preference of mine or a trade-off I own, as lettered options with their
  cost plus *"or another shape"*; every other choice is yours to take later.
- Each round is a stop: put its questions in `frame.asked`, and print *"Answer
  in your own words — `N: skip` is a real answer. Say `plan` to stop asking."*

**Answers** go verbatim into the task's `business-context.md` (created with
front matter `title: "{task} — business context"`, today's `created`, tag
`context`), one `## <handle>` per answer with the `Q:` line first. Never
smoothed; a skip is `skipped — no context to give`; an earlier block is never
edited. Then derive the next round: drop what an answer settled, ask again
what it reshaped, answer what it asked back, look up what it handed to you.
Nothing left, or `plan` → `frame.context: "done"`.

## 5. Interface round

In scope: the `pub` items of a library crate, an API between modules or
crates, a format another tool reads (a file, a CLI subcommand or flag, a
socket command, an environment variable). A binary's internals are not.
Nothing in scope → `frame.interface: "none"`, one line.

Otherwise name the form, with *"say `switch` for the other form"*:

- **surface**, when the change creates a crate, module or format, or reshapes
  a public surface: one round per module or format, every item a numbered line
  in the language's syntax marked `+`/`-`/`~` (`old → new`), with lettered
  options where there is a real choice;
- **decisions**, when it only adds to a surface that keeps its shape: the
  choices only.

I answer by number; what I do not mention stands; `plan` accepts the rest.
Each round is a stop. My answers go to `business-context.md` under
`## interface-<module>`, and the surface as agreed to `interface.md` in the
record dir, one `## <module or format>` per round. Then
`frame.interface: "done"`.

## 6. My page

**Why:** reading a diff and approving it is recognition, and I forget how a
part works days later. Writing down how it works, and what the change will
make true, before the code exists — and comparing that with the code at
`land` — is what makes it last.

`understanding.md` in the record dir is **mine**: every sentence in it is my
words or copied from the brief. Create it at once, so there is a file to open:

```markdown
---
title: "TASK — Understanding"        (a named aspect: "TASK — Understanding: NAME")
created: YYYY-MM-DD
tags:
  - understanding
---

## Now

## Afterwards
```

**Seed it from the brief** and `issue.md`, so that I do not repeat what I
already wrote: a sentence on how the part works today goes under `Now`, one on
what should be true once the task is done under `Afterwards`. Copy the
sentences; change only what one needs to stand alone under its heading
(*"should be"* → *"is"*, a pronoun → its noun). Leave out instructions, reasons
and anything that fits neither heading. Add nothing from the code or from your
own reading; a heading the brief says nothing about stays empty. A page that
already holds text is not seeded again.

Print its full path, from `/home` on, alone on its line, then the seeded
sentences under their headings, and ask: *"Seeded from the brief. Under Now,
how the part this task touches works today; under Afterwards, what will be
true once it is done. Only what matters for this task: correct it, and add what
is missing. Ask me anything first. Edit the file, or say it here and I write
your words into it. Say `done` when it stands, or `skip`."* With nothing
seeded, leave out the first sentence. That is a stop, for as many turns as I
take.

- **My questions lead.** Answer the one I asked, directly, in prose, with the
  `file:line` it rests on, and stop there. Never explain what I did not ask
  about, never answer with a test question, and beyond the seed never draft
  text for the page, not as a suggestion either.
- **What I say for the page is written down as I said it**, under the heading
  I name or the one it plainly belongs to. I may be dictating: correct only a
  name from the code that the transcription garbled, and say which. Nothing is
  rephrased, shortened or reordered. Print what you wrote.
- **On `done`**, read the page and compare `Now` with the code. Say plainly
  which sentence does not match, what the code does and where; I fix it or say
  it stands. `Afterwards` is my prediction: judge nothing in it.
  `frame.page: "done"`.
- **`skip`** → `frame.page: "skipped"`, and the file is removed, seed
  included.

## Exit

Print the frame, then `aspect_stage(stage: "plan")` and load `stage-plan` in the
same turn:

```
done when  <observation>
context    <n> answers | skipped
interface  none | <n> items agreed
page       written | skipped
```
