---
name: research
description: Answer a question about a library, engine or dependency API as an answer-card file in the current task's research/ dir — slots of full sentences, copied snippets and verbatim quotes with links — or which techniques/approaches exist to do something, as an option-matrix, or how a technique or mechanism works, as an ASCII mechanism-figure; one run may write several linked cards. Use whenever I ask how to do something with an API or crate, which techniques/approaches exist for a problem, or how a technique or mechanism works, with or without /research.
argument-hint: '<question, or several> [--seed <card>]'
allowed-tools: Bash(hresearch:*), WebSearch, Read, Grep
---

Answer the question given after `/research` (or, when invoked by description, my
last message) as one or more fixed-shape research files — every claim in a
slot, tied to a fetched source, and written so it reads on its own. Research
writes no code: the only files it writes are in this task's `research/` dir.
Reading the project is fine, and an item may refer to a part of it by
`path:line`.

## Write it in full

No section has a size limit, and none is wanted: never shorten, merge or drop
content to keep a card small. Every item, cell and caption is written in full
sentences that a reader understands without opening the sources — not
telegraphic fragments, not `a → b → c` chains standing in for a step. An item
may run over several lines (`\n` in its text): a step with sub-steps, a
verdict that needs a paragraph. A snippet is the whole contiguous block the
answer needs — the whole function, the whole example — never a fragment cut to
fit.

## One run, several cards

A run writes one card per question it answers, and may answer several:

- **I list several questions** in one invocation — each gets its own card,
  its question passed to `new` verbatim.
- **One question has parts** that want different shapes or stand as questions
  of their own — how a mechanism works *and* examples to try on it, which
  approaches exist *and* how to use the chosen one. Split it: one card per
  part, each part's question written as one sentence and passed to `new`. A
  question that is one thing stays one card; do not split to make cards
  smaller.

Run `new` for every card before rendering any of them, so each card's dir
exists and the cards can link to each other. Link every card of a run to the
others it belongs with (`see`, below).

## Links

A card links to another card, or to any file in the notes repo, by a target:

- a card: `<project>/<topic>/<task>/<stem>` — the stem is the sources dir's
  name, `<date>-<slug>`;
- any other notes file: its path under `notes/`, e.g.
  `securi-noire/spectre/wake_up/design/03-rollback.md`.

Two places hold one, in every shape:

- `"see": ["<target>", …]` — the card's own list of related cards and files;
- `[[<target>]]` inline, in a verdict or how item, a matrix cell or the
  matrix verdict, or a figure caption — where a claim leans on the other card.
  Never inside a snippet, a quote or the figure itself; those are copied or
  drawn, not written.

`render` refuses a target that does not exist. Link the design or notes file
a question came from with `see` rather than writing its path into a verdict.
`hresearch search --links-to <card>` lists the cards linking to one.

## What I have open

Run `hresearch focus` before the first `new`. It prints `<path>:<line>:<col>` for
each file I have on screen in Helix, `(cursor)` marking the one I am in, and
nothing when there is none.

- When my question leans on what I am looking at ("this shader", "here", "this
  function") or leaves the engine, crate, language or version open, read those
  files around the line given and answer for what they use. A file that has
  nothing to do with the question is ignored, and so is one that is itself a
  research card, unless I ask about that card.
- A `maybe` line is a guess at a file name that was cut off: use it only when the
  file fits the question.
- The question still goes to `new` verbatim. What the files settled is said in
  the verdict, by `path:line`, so the card reads without knowing what was open.
- When `focus` fails, go on without it.

## 0. Pick the shape

`hresearch new "<question verbatim>"` decides the shape and reports it on
stderr as `shape: <x> (from question)` — that is the shape this question is
answered in, and `hresearch render` refuses a card in any other shape. A
question asking which techniques, approaches or options exist for a problem
— a survey of alternatives ("which techniques exist to …", "what approaches
are there for …") — is an **option-matrix**. A question asking how a
technique, algorithm or mechanism works internally ("how does a flow field
pathfinder move many agents", "how does X work") is a **mechanism-figure**.
Anything else — "how do I use this API", "what does this function do" — is an
**answer-card**. Everything below step 0 is common to all three; where they
differ it says which shape it's for.

Pass `--shape card|matrix|figure` on `new` only when the classifier's guess
plainly contradicts what the question is actually asking (e.g. "what options
does this function take" is an API question, not a survey — `--shape card`);
judge the override against the same three definitions above, since that is
what `render` will hold the answer to.

1. `hresearch new "<question verbatim>"` first, once per card — never
   render a later question into an earlier question's dir, and never pass a
   dir this command did not just print in this task. Its stdout is the
   sources dir — every other `hresearch` call in this run takes that path.
   When the invocation carries `--seed <card>`, run
   `hresearch new --seed <card> "<question verbatim>"` instead. Its stderr
   names the near miss's sources: fetch the ones relevant to this question
   with `hresearch fetch` as usual — `(cached)` means the stored copy was
   used and no request was made, and a `fetch again` source is fetched like
   any other.
2. Search with `WebSearch`. Every page you intend to cite is fetched with
   `hresearch fetch <dir> <url>` — never `WebFetch` for a page you'll cite,
   because a cited quote or precedent has to be checkable against the stored
   copy `fetch` makes. Read or `Grep` the stored `<id>.txt` files to find the
   sentences and code you need.
3. Prefer docs.rs (or the crate's own docs) for API facts, and a GitHub `blob`
   link into the crate's `examples/` or source for a card's snippet or a
   matrix's precedent.

A `render: shape: the question called for <x>, got <y>` error means the JSON
you sent is in the wrong shape for what this question was recorded as — fix
the JSON to answer in shape `<x>` and render again. Never re-run `new` to get
a different shape than the one it already picked; that is what `--shape` on
the original `new` call is for.

## Tag it, before the reply

Every shape's last step is a one-line reply. Before it, once the file has
rendered, tag the card so it can be found again by topic:

```
hresearch tags
hresearch tag <dir> <tag>...
```

Pick 1–4 tags naming what the card is *about* (`tilemap`, `collision`,
`asset-loading`). Reuse a tag `hresearch tags` lists whenever one fits;
coin a new one only when none does. A tag is `[a-z0-9-]+`.

## Answer-card

4. Fill the slots the question needs, and leave the others out — a card holds
   at least one, and a slot left out is simply not shown:
   - **verdict** — the answer itself, as many items as it takes.
   - **how** — the numbered steps, as many as it takes.
   - **snippet** — one contiguous block of code or config, whole, showing the
     approach the `how` steps describe, in the form they describe it. When a
     fetched source has code in that form, copy it verbatim, never edited, not
     even a rename. When the sources only have it in another form, or only in
     prose, write it yourself and mark it `"composed": true`. Name its language
     with `"lang"` when it is not Rust (`"lang": "toml"`).
   - **breaks** — the source's own sentences about a pitfall or caveat, not
     your paraphrase of it.
   - **source** — generated by the tool; you never write it.
   A claim with no fetched source backing it carries
   no `src` and renders `[unsourced]` — never state it as if it were sourced.
5. Render:
   ```
   hresearch render <dir> - <<'JSON'
   { "verdict": [...], "how": [...], "snippet": {...}, "breaks": [...],
     "see": [...] }
   JSON
   ```
   A `render:` error names the slot and the problem — fix the JSON (drop or
   re-copy the offending text, mark it unsourced or composed, or leave the
   slot out) and render again. Never write `card.json` or the `.hresearch` by
   hand.
6. Reply in the pane with one line per card written: its path. Nothing else —
   the cards are the answer, not a summary of them.

## Option-matrix

4. Pick every technique that is genuinely a candidate, at least 2, as an
   option.
5. Pick the **criteria** for this question — the ones the techniques
   actually differ on and the choice turns on, at least one. They are chosen
   per question; nothing about a project fixes them. Every cell must be filled
   for every option, in full sentences that say what the option does on that
   criterion and why — `Up to 2.6x, because only 39% of the grid is wet`, not
   `≤2.6x, 39% wet`. One more row is always there and is not in `criteria`:
   - **precedent** — for each technique, `hresearch fetch` an example, crate
     or repo that implements it and cite it as `{"src": k}`;
     `{"none": true}` when no precedent was found. Never a `text` cell here.
6. `verdict` names exactly one option — pick one, never "it depends" — and
   its text says why, in full sentences.
7. Render:
   ```
   hresearch render <dir> - <<'JSON'
   { "shape": "matrix",
     "criteria": ["<criterion>", "<criterion>"],
     "options": [ {"name": "...", "cells": {
         "<criterion>": {"text": "...", "src": 1},
         "<criterion>": {"text": "..."},
         "precedent": {"src": 2} } }, ... ],
     "verdict": {"option": "...", "text": "..."},
     "see": [...] }
   JSON
   ```
   A `render:` error names the cell and the problem (an unknown or missing
   criterion, a criterion named `precedent` or `verdict`, a verdict naming no
   option, a precedent cell with no `src` or `none`, a link to nothing) — fix
   the JSON and render again. Never write `card.json` or the `.hresearch` by
   hand.
8. Reply in the pane with one line per card written: its path.

## Mechanism-figure

4. `hresearch fetch` the source that explains the mechanism — a paper,
   article, docs page or reference implementation.
5. Draw the mechanism as an ASCII figure: its stages left to right or top to
   bottom, joined by arrows (`───►`, `→`, `↓`), each stage a small box or grid
   showing the data it holds, labelled as fully as it needs. Enough detail
   that someone could implement from the figure alone, at whatever size that
   takes. Anything that is not the mechanism — examples, exercises, variants
   — is a card of its own in the same run, linked with `see`.
6. Write the caption with a `src` — the sentences that say what the figure
   itself can't show.
7. Render:
   ```
   hresearch render <dir> - <<'JSON'
   { "shape": "figure",
     "figure": "line one\nline two\n...",
     "caption": {"text": "...", "src": 1},
     "see": [...] }
   JSON
   ```
   `figure` may also be a JSON list of line strings. A `render:` error names
   the line or the caption and the problem (fewer than 3 lines, a tab, no
   drawing character anywhere, a caption with no `src`, a link to nothing) —
   fix it and render again. Never hand-write the figure
   around a rejection; redraw it. Never write `card.json` or the `.hresearch` by
   hand.
8. Reply in the pane with one line per card written: its path. The figure is
   a notes file, and a throwaway interactive visual (a plot, a live viewer) is
   allowed alongside it but is never the default medium; the figure is the
   answer.
