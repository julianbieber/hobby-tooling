# hmap

| Field        | Value                                                        |
| ------------ | ------------------------------------------------------------ |
| Type         | terminal app (ratatui) in its own zellij session             |
| Binary       | `hmap`                                                       |
| Owner        | @julianbieber                                                |
| Dependencies | `zellij`, `hx` and `chobby` on PATH                          |
| Status       | prototype                                                    |

## Description

Reads a **repo map**: markdown pages that give a high level understanding of a
directory of code, small diagrams mixed with text, linked to the code. Any concept on a
page can be expanded: a question typed there goes to Claude, which writes a further
page. Pages are files, so they can be read again later without Claude.

```
hmap [<dir>] --map <location>        explore <dir> with the map at <location>
hmap view [<dir>] --map <location>   the viewer itself, which that session runs
hmap check [<dir>] --map <location>  list what does not hold; exits 1 when something
```

`<dir>` defaults to the current directory. `<location>` always has to be given and must
hold an `index.md`; nothing is assumed about where maps live.

The session is called `hmap-<directory name>`. Its first tab is the map, its second the
Claude that writes pages, on the hobby account. A second `hmap` on the same directory
attaches to it; with another map it is refused until the running session is ended.

## Keys

| key | does |
| --- | --- |
| `ü` / `ä` | to the previous / next heading, box or link; scrolls through text without one |
| `#`, `enter` | follow: a code link opens in `hx`, a page link opens the page, a box goes to the section of the same name |
| `ö` | back to where you were |
| `e` | expand the selected heading or box; on a link, the section it is in |
| `n` | open the page Claude just finished |
| `Ü` / `Ä`, `space`, `PageUp` / `PageDown` | scroll |
| `g` / `G` | top / end |
| `q` | close the viewer |

The arrow keys work like `ü ä ö #`, and a click selects or follows.

**hx** opens to the right of the map on the first code link; later links go to that same
pane, whatever mode it is in. **Expanding** works while Claude is still on an earlier
request: it takes them in order.

## Pages

A page is `<location>/<name>.md`.

- `[label](src/city.rs#candidate)` links to code, relative to `<dir>`. The name is looked
  up when the link is followed, so it survives lines moving. Without `#name` the file
  opens at its top. A link that no longer leads anywhere is drawn struck out.
- `[[name]]` or `[[name|label]]` links to a page.
- Front matter: `title` and `created`; on an expansion also `expands: index.md#Concept`
  and `request: "<what was asked>"`. The viewer lists a page under the concept it
  expands, so adding one changes no other page.

A diagram is a fenced block:

````
```diagram
caption: A city grows until its land stops keeping up.
Land: fields, woods, seams | *Stores: six resources | People: eat, build
- | Traders: buy cheap, sell dear | -

Land -> Stores: workers
Stores -> People: food, goods
Stores -> Traders: surplus
Traders -> Stores: shortage
```
````

Each line is a row of boxes split by `|`, with `-` for an empty cell, small text after
`:` and `*` for the box that matters most. The arrows follow after a blank line. Boxes
stay where the page puts them; on a screen too narrow for the rows they are turned into
columns, and below that into a list.

## Install

`just install-hmap` from the repo root.

## Known limitations

- Names are found by a declaring keyword (`fn`, `struct`, `class`, `def`, …) in front of
  them. Fields, enum variants and macros are not found.
- Two directories with the same name share a session name, so only one can be open.
- A request is tracked by the viewer that sent it. After closing the viewer the page
  still appears, without the note that it is being written.
- Characters wider than one cell shift a diagram's borders.
