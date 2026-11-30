# hlib

| Field        | Value                                                              |
| ------------ | ------------------------------------------------------------------ |
| Type         | terminal app (ratatui) in its own zellij session                   |
| Binary       | `hlib`                                                             |
| Owner        | @julianbieber                                                      |
| Dependencies | the `hresearch` lib, `zellij` on PATH, the `hlib` zellij layout    |
| Status       | experimental                                                       |

## Description

A library over every research card of every project, used from outside any task:
nothing about it depends on the project being worked on, and it never runs inside an
`hcdev` session.

```
hlib        attach to the `hlib` zellij session, creating it when absent
hlib tui    the library screen itself (the pane that session runs)
```

From inside another zellij session `hlib` switches the client over; anywhere else it
attaches in the current terminal.

## The screen

The card list (newest first, or best match while searching) on the left; the selected
card, the cards related to it, and the cards linking to it on the right.

| key | does |
| --- | --- |
| `/` | search as you type — question, card text, identifiers, URLs, tags, as prefixes |
| `t` | pick tags to filter by; a card must carry every one picked |
| `s` | cycle the shape filter: card, matrix, figure, all |
| `d` | date range `FROM..TO`, either side empty, a side may be a prefix (`2026-10`) |
| `c` | clear every filter |
| `a` / `x` | add / remove tags on the selected card, `tab` completing from the tags in use |
| `tab` | move to the related list, then the linked-from list; `l` there selects that card in the main list |
| `enter` | open the card in hx |
| `J` / `K` | scroll the card |
| `R` | re-read the index |

**Related** means sharing a cited source, a tag, a crate, or the task, ranked in that
order; each row says which. **Linked from** lists the cards whose `see` or inline
`[[…]]` names this one.

**hx** opens in one pane to the right of the list. The first `enter` creates it; later
ones send `:open <path>` to that same pane, so the session never holds more than one.
Its pane id is kept in `$XDG_RUNTIME_DIR/hlib/hx-pane`; a pane that was closed or has
exited is replaced.

## Data

`hlib` reads the research index (`~/.cache/hresearch/index.sqlite`) through the `hresearch`
lib, which brings it up to date on every open. Tag edits go through the lib's `set_tags`.
The schema contract is in `skills/research/README.md`, *The index*.

## Install

`just install-hlib` builds the binary; `just install-shell` links the `hlib` layout.
