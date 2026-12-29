# Research

| Field        | Value                                    |
| ------------ | ----------------------------------------- |
| Type         | skill + CLI tool (`tools/hresearch`)      |
| Install path | `~/.claude-hobby/commands/research.md`, `hresearch` in `~/.cargo/bin` |
| Owner        | @julianbieber                             |
| Dependencies | cargo (to build `hresearch`)              |
| Status       | experimental                              |

## Why

Research answers any question in any project with a concise result. Reading
LLM-generated prose as a research result isn't wanted, so a question gets
answered as a **card**: the slots the question needs, each filled with something
checkable, in full sentences that read without the sources. No section has a size
limit: a limit made the model cut snippets mid-function, cram two claims into one
verdict and write matrix cells nobody could read without the sources. One run may
write several cards, and cards link to each other. Research writes no code; it may
read the project and refer to parts of it by `path:line`.

## Picking the shape

`hresearch new "<question>"` classifies the question and records the result
in `shape.txt`, deterministically, on the lowercased question with whitespace
collapsed, rules tried in this order:

1. **matrix** — a survey word follows `which`/`what`
   (`which techniques exist to …`, `what approaches are there for …`), or the
   question contains `ways to`, `alternatives to` or `approaches to`.
2. **card** — a how-to about the asker's own use: `how do/can/should/would
   i/you/we …`, or `how to …`.
3. **figure** — asks how a thing works: starts with `how does/do/is/are …` or
   `how a/an/the …`, starts with `explain how`, or contains `how … works`.
4. otherwise **card**.

| question | shape |
|---|---|
| how do I set up colliders with avian? | card |
| how to set up colliders with avian | card |
| what does Collider::trimesh_from_mesh do | card |
| which techniques exist to simulate water flow | matrix |
| what approaches are there for procedural terrain | matrix |
| how does a flow field pathfinder work | figure |
| how does a flow field pathfinder move many agents | figure |
| how a flow-field pathfinder moves 200 agents | figure |

`new --shape card|matrix|figure` overrides the classifier — `new` records the
flag's shape and reports it as `shape: <x> (override)` instead of
`(from question)`. Once recorded, `render` refuses a `card.json` in any other
shape (`render: shape: the question called for <x>, got <y>`), and `check`
reports the same mismatch as a failure — a dir made before this existed, with
no `shape.txt`, is unconstrained and renders in whatever shape its `card.json`
names.

## The card screen

A `.hresearch` file, `research/<date>-<slug>.hresearch`, one per question —
Helix highlights it through `tree-sitter-hresearch` (in the Helix fork), and `gd`
on a link, or on a `[k]` ref, opens it in the browser (`lsps/hobby-research-lsp`):

```
<question>  <date>

verdict  <the answer>
         <its second line> [k]
how      1. <step> [k]
         2. <step>
            <more of the step> [unsourced]
snippet  <code showing the how steps, copied from a source or composed>
         ↳ <link>#L<a>-L<b> [k]
breaks   "<a caveat, the source's own words>"
         — <url> [k]
see      <project>/<topic>/<task>/<stem>
         <path under notes/>
source   [k] <url>
```

Only the slots the card fills are there, always in this order. An item may span
lines: its continuations are indented under its text and its `[k]` ends its last
line; a long line runs on, for the editor to wrap. Every claim traces to a link
(`[k]`) or is shown `[unsourced]`. A composed snippet ends `↳ composed`, and one in
another language than Rust names it first: `↳ toml · composed [k]`.

## Links

A **target** names what a link points at: a card as
`<project>/<topic>/<task>/<stem>` (four segments, no `.` in the last), anything else
as its path under `notes/`. A card exists for linking once `new` has made its
sources dir, so the cards of one run can link to each other before all of them are
rendered; any other file has to exist.

Every shape takes `"see": ["<target>", …]`, rendered as a `see` section before the
sources, and an inline `[[<target>]]` in a card's verdict and how items, a matrix's
cells and verdict text, and a figure's caption — never in copied or drawn text.
`render` refuses a target that does not exist, and `check` fails once one is gone.

`gd` on a `see` line or a `[[…]]` opens the target in Helix (a card at its
`.hresearch`); on a URL or `[k]` it still opens the browser. The index records every
target, so `hresearch search --links-to <card>` and `hlib`'s **linked from** list show
the cards linking to one.

## File layout

```
research/<stem>.hresearch                  the card, generated — never hand-edited
research/sources/<stem>/
  question.txt                             the question, verbatim
  shape.txt                                the shape `new` picked for this question
  sources.json                             [{id, url, fetched}]
  <id>.txt                                 the stored, fetched text of that source
  card.json                                the slots — the card's actual input
  tags.json                                ["tag", …] — written only by `hresearch tag`
  retracted.json                           {reason, retracted} — written only by `retract`
```

`<stem>` is `<date>-<slug>`, deduplicated with a `-2`, `-3`, … suffix.

## The index

`hresearch search` reads `~/.cache/hresearch/index.sqlite` (under
`$XDG_CACHE_HOME` when set), a SQLite FTS5 index over every project's
`notes/*/*/*/research/sources/*/`. It is derived and never committed: every
query first re-indexes any card whose `question.txt`, `card.json`,
`sources.json`, `tags.json`, `retracted.json` or `.hresearch` changed, and drops
cards that are gone, so nothing has to be rebuilt by hand; `hresearch refresh`
does only that step. Deleting the file is always safe. No model is in the
query path.

A sources dir counts as a card only once it has both `card.json` and its
rendered `.hresearch`; an unanswered question is not indexed.

Indexed per card: the question, every string in `card.json` (verdict, steps,
snippet, quotes, matrix cells, figure lines, caption), Rust identifiers from
docs.rs item URLs (`struct.TilemapChunk.html`) and CamelCase names in that text,
every URL in `sources.json`, its tags, and project/topic/task, plus the stored text
of every source it cites. A source stored as binary (a PDF) is not searched.

Terms are ANDed, and each may match in the card's own text or in a source's. A term
of three letters or more matches anywhere in a word: `margin` finds
`CollisionMargin`. A shorter one matches only at the start of a word of the card's
own text. Cards matching in their own text come first, those matching through a
source after them.

**The schema has one definition**, the `hresearch` lib's `index` module, and
every reader — the CLI, `hlib` and `hobby-research-lsp` — goes through it rather
than through the file. `PRAGMA user_version` (`SCHEMA_VERSION`, 5) names the
layout: `cards`, `crates(dir, crate, version)`, `tags(dir, tag)`,
`urls(dir, url)`, `idents(dir, ident)`, `links(dir, target)` and the FTS5 tables
`docs(dir, question, body, idents, urls, tags)` and `fulltext(card, sources)`, whose
rowids are those of `docs`. A change to any of them bumps the version; an index
of any other version is rebuilt on open.

**Tags** are free-form, `[a-z0-9-]+`, kept sorted and deduplicated in
`tags.json` beside the card. `/research` tags each card it renders, preferring
tags `hresearch tags` already lists; `hlib` adds and removes them by hand. Both
go through the lib's `set_tags`, so it is the only writer of the file.

**crate@version** comes from the cited URLs:

- `docs.rs/<crate>/<ver>/…` → `<crate>@<ver>`; `latest` or `*` → `unpinned`
- `github.com/<owner>/<repo>/blob/<ref>/<path>` → the crate is `<name>` when the
  path starts `crates/<name>/`, else `<repo>`; the version is `<ref>` without a
  leading `v` when it is a version number, else (`main`, a branch) `unpinned`
- any other host names no crate

Names compare with `-` folded to `_`. The card's crate is the one most of its
URLs name (ties to the earliest), at its most-cited pinned version, or
`unpinned` when none is pinned. A card naming no crate prints `-`.

**The tag** compares that against the `Cargo.lock` of the worktree search was
run in — the nearest one walking up from the current directory to the worktree
root, or else the only `*/Cargo.lock` one level below the root:

| tag | when |
|---|---|
| `current` | the lock holds the crate at the card's version |
| `other-version` | the lock holds the crate at a different version |
| `unpinned` | the card's version is `unpinned` |
| `-` | outside a worktree, no lock found, or the crate is not in it |

**`space S`** in Helix, from any `.rs` or `.md` buffer, lists the same cards:
`hobby-research-lsp` answers `workspace/symbol` from the lib's `Index::symbols`,
for the workspace root, which uses the index, filters and tag above. Each card yields its question, the identifiers it cites and
its `crate@version`; the picker's container column reads
`<project>/<task> <crate>@<version> <tag>`, and Enter opens the card at the line
naming the identifier. `just install-research` installs it; the Helix fork's config attaches it.

**stale** lists every card that pins a crate below the newest version of that
crate in a `Cargo.lock`, one line per card and crate:
`<date> <shape> <crate>@<pinned> -> <locked> <question>  <path>`. It reads the
worktree's lock, or the file named with `--lock <path>` from anywhere, and
exits 2 when it has neither. It is a report and never deletes or edits a card.
It exits 0 when it listed something and 1 when it did not.

**retract** `<card.hresearch> "<reason>"` hides a wrong card from `search`,
`space S` and `stale`, and keeps the reason in
`research/sources/<stem>/retracted.json` next to the card, so it travels with
the notes repo. Deleting that file un-retracts the card. A missing card exits 1
and an empty reason exits 2.

## The source store

Pinned sources are kept in `$XDG_CACHE_HOME/hresearch/sources/` (default
`~/.cache/hresearch/sources/`), one file per URL, shared by every task. A URL
is pinned when it names a fixed version: a full `x.y.z` on docs.rs, or a
version-shaped tag (`v1.2.3`) on a GitHub `blob`. `latest`, `main`, a branch
and a docs.rs `0.19` (a semver range) are never stored and never served, so
they are fetched every time. `hresearch fetch` serves a stored URL without a
request and prints `(cached)`; the text is the same one `render` checks quotes
against.

`hresearch new --seed <card>` copies the pinned sources of a near-miss card
into the store and lists the rest on stderr as `fetch again`. The new dir's
`sources.json` starts empty: the run fetches what it cites. Deleting the store
is always safe.

## Card JSON

```json
{ "verdict": [ {"text": "...", "src": 1} ],
  "how":     [ {"text": "...", "src": 2} ],
  "snippet": {"code": "...", "src": 2},
  "breaks":  [ {"quote": "...", "src": 1} ] }
```

Every slot is optional and a card needs at least one; leave a slot out rather
than writing it empty. `verdict` and `how` hold any number of items, each a string
of any length, `\n` starting a continuation line. `see` is optional on every shape.
`src` is optional on `verdict`/`how` items (a missing
one renders `[unsourced]`), and **required** on every `breaks` item and on a
copied snippet.

A snippet shows the approach the `how` steps describe. When no source has code in
that form, it is written by hand and marked composed; it is not checked, and `src`
is optional:

```json
"snippet": {"code": "[dependencies]\nbevy_rand = { version = \"0.16\", features = [\"wyrand\"] }",
            "composed": true, "lang": "toml", "src": 1}
```

`lang` names the snippet's language, Rust when absent.

## The verbatim rule

A copied `snippet`'s code and a `breaks` quote must appear, whitespace-normalised,
in the stored text of the source they cite — `hresearch render` refuses to write
the card otherwise. `hresearch check --live <card.hresearch>` re-fetches those
sources fresh and re-runs the same check, which is how a card is audited after
the fact rather than only trusted at write time.

## The option-matrix screen

A question of the form "which techniques exist to …" is answered as a
**matrix** instead: `research/<stem>.hresearch`, the verdict first, then one block
per option with a line per criterion:

```
question: which techniques exist to simulate water flow

verdict         heightfield pipes — Start here: it is the cheapest that still
                gives rivers and pools.

── heightfield pipes ──
looks like      Rivers and pools, with no splashing. [1]
cost per frame  One pass over every cell.
precedent       [1]

── SPH particles ──
looks like      Droplets and splashes.
cost per frame  O(n log n) in the particle count, for the neighbour search.
precedent       none found

[1] <url>
```

A block per option rather than a table, because cells are full sentences: a table
of them is hundreds of columns wide.

**Criteria are chosen per question** — at least one, named in the matrix JSON's
`criteria` list — because what techniques differ on depends on the question,
not on the project. "One line per criterion" stays checkable against that list.
Two rows are fixed and are never criteria:

- **precedent** — a link to an example/crate/repo implementing the technique,
  or `none found`.
- **verdict** — the one column to pick.

A matrix written before `criteria` existed, with the old fixed jam/Bevy rows,
no longer validates.

## Matrix JSON

```json
{ "shape": "matrix",
  "criteria": ["looks like", "cost per frame"],
  "options": [
    { "name": "heightfield pipes",
      "cells": {
        "looks like": {"text": "rivers, pools", "src": 1},
        "cost per frame": {"text": "O(cells)"},
        "precedent": {"src": 3}
      } },
    { "name": "cellular automaton",
      "cells": {
        "looks like": {"text": "falling sand"},
        "cost per frame": {"text": "O(cells)"},
        "precedent": {"none": true}
      } }
  ],
  "verdict": {"option": "heightfield pipes", "text": "start here"} }
```

Rules `render` enforces:

- At least 2 options, unique `name`s.
- `criteria` is a list of at least one unique name, none of them `precedent`
  or `verdict`.
- Every option's `cells` has exactly the listed criteria plus `precedent`, no
  extras.
- A non-precedent cell's `text` is any non-empty string; `src` is optional and
  must be in `sources.json`.
- A `precedent` cell is exactly `{"src": k}` (k in `sources.json`) or
  `{"none": true}` — never a `text` cell.
- `verdict.option` must name exactly one option; `verdict.text` is any
  non-empty string.

Names, criteria, cell texts and the verdict text may all span lines with `\n`.

## The mechanism-figure screen

A question of the form "how does X work" is answered as a **figure** instead:
`research/<stem>.hresearch`, an ASCII drawing of the mechanism with a sourced
caption underneath — no slots:

```
question: how does a flow field pathfinder move many agents

    goal ●          cost field            flow field
    ┌───────┐      ┌───────┐             ┌───────┐
    │ . . ● │      │ 4 3 0 │             │ → → ● │
    │ . █ . │ ───► │ 5 █ 1 │ ────────►   │ ↑ █ ↑ │
    │ . . . │      │ 6 5 2 │             │ → → ↑ │
    └───────┘      └───────┘             └───────┘
    one BFS from the goal per frame; every agent reads one arrow [1]

[1] <url>
```

## Figure JSON

```json
{ "shape": "figure",
  "figure": "line one\nline two\n...",
  "caption": {"text": "one BFS from the goal per frame; every agent reads one arrow", "src": 1} }
```

`figure` may be the multi-line string shown above, or an equivalent JSON list
of line strings — both render identically. `caption` is always exactly
`{text, src}`; unlike a card's slots, its `src` is never optional, because the
text under the figure is where the figure's source has to live.

Rules `render` enforces:

- At least 3 lines, no tabs, any width.
- At least one drawing character somewhere in the figure — box-drawing,
  arrows, block elements, geometric shapes, or one of `|+/\<>^=#` — or it's
  prose with line breaks, not a figure.
- `caption.text` is any non-empty string, `\n` starting a new line;
  `caption.src` is required and must be in `sources.json`.

## Commands

```
hresearch focus                     the files on screen in hx beside the caller
hresearch new "<question>" [--shape card|matrix|figure] [--seed <card>]
                                     create the sources dir, print its path
hresearch fetch <dir> <url>         fetch and store a source, print its id (`(cached)` when served from the store)
hresearch render <dir> [-] <<JSON   validate the card JSON (stdin, or card.json) and write the file
hresearch check <card.hresearch> [--live] [--require <slot>]...
hresearch search [<term>...] [--crate <name>[@<ver>]] [--shape card|matrix|figure] [--project <p>] [--tag <t>]...
                 [--links-to <card>]
                                     search every project's cards, from any directory
hresearch tag <card> <tag>... [--remove]
                                     add (or remove) tags, print the card's tags after
hresearch tags                      every tag with its card count, most used first
hresearch refresh                   bring the index up to date, print nothing
hresearch stale [--lock <Cargo.lock>]
                                     cards pinned below the lock, a report only
hresearch retract <card.hresearch> "<reason>"
                                     hide a wrong card from search, space S and stale
```

`focus` prints `<path>:<line>:<col>` for every split of every `hx` pane in the
caller's zellij tab, `(cursor)` marking the split each `hx` has focused. It
prints nothing, and exits 0, outside zellij or with no `hx` in the tab. Helix
reports its open files nowhere, so this reads the pane's screen: buffers not in a
split are not seen, and the statusline has to be `mode, spinner` / `file-name` /
`diagnostics, selections, position, …` with the mode names `NORMAL`, `INSERT` and
`SELECT`. A narrow split cuts its file name off; the name is then matched against
the repo's files and the names in the buffer line. When several fit, each is
printed as a `maybe` line, or only their number when there are more than five.

`check` prints `shape: card`, `shape: matrix` or `shape: figure` first, then
shape-specific lines: a card's `slots:`/`claims:`, a matrix's
`criteria:`/`options:`/`verdict:`/one `precedent:` line per cited link, or a
figure's `figure: <n> lines, <w> cols` and `caption: [k] <url>`. `--require`
only applies to a card's slots — on a matrix or a figure it fails with
`--require: not applicable to a <shape>`. `check` also verifies the `.hresearch` is
byte-identical to a re-render of its `card.json` — a hand edit to the file
fails it, for any shape.

`search` prints `<date> <shape> <crate@ver> <tag> <question>  <path>` per hit,
best match first (newest first with no terms), `<path>` being the absolute
`.hresearch` path after two spaces. Each `--tag` keeps only cards carrying it.
`--links-to` keeps only cards linking to the card given — a `.hresearch` path, its
sources dir, or a target.
It exits 1 with nothing on stdout when nothing matches.

`tag` takes the card as `retract` does, a `.hresearch` path or its sources dir;
a missing card exits 1 and a tag outside `[a-z0-9-]+` exits 2, writing nothing.
`tags` prints `<count>\t<tag>` per line, retracted cards not counted. See [The index](#the-index).

`fetch` and `render` both refuse a `dir` that isn't one of the current task's
own sources dirs — a dir belonging to another task, or one `new` never
created — exiting 2 rather than reading or writing into it. That, plus `new`
always resolving the task from the current directory, is what keeps a
session's answers out of another task's `research/`.

## Install

`just install-hresearch` builds `tools/hresearch` into `~/.cargo/bin`; `just
install-skills` links `/research`.
