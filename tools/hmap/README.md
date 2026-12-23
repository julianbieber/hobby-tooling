# hmap

| Field        | Value                                                        |
| ------------ | ------------------------------------------------------------ |
| Type         | terminal app (ratatui) in its own zellij session             |
| Binary       | `hmap`                                                       |
| Owner        | @julianbieber                                                |
| Dependencies | `zellij`, `hx`, `chobby` and `claude` on PATH; `vibe` for `--agent vibe`; `gh` for pull requests |
| Status       | prototype                                                    |

## Description

Reads a **repo map**: markdown pages that give a high level understanding of a
directory of code, small diagrams mixed with text, linked to the code. Any concept on a
page can be expanded: a question typed there goes to Claude, which writes a further
page. Pages are files, so they can be read again later without Claude. When the code moves
on, the viewer says which pages are behind it, and one key has Claude bring them up to date.

```
hmap [<dir>] --map <location> [--profile <hobby|work>] [--agent <claude|vibe>]
                                     explore <dir> with the map at <location>
hmap view [<dir>] --map <location>   the viewer itself, which that session runs
hmap check [<dir>] --map <location>  list what does not hold or is behind the code;
                                     exits 1 when something is
hmap [<dir>] --map <location> --diff <worktree|branch|number>
                                     read the map against that worktree, branch or pull
                                     request; `view` and `check` take the name of one that
                                     is there
hmap list <maps> [--projects <dir>]...
                                     every map in the directory <maps>: how it stands
                                     to its code, and open, refresh or make one, or
                                     read one against a branch
```

`<dir>` defaults to the current directory. `<location>` always has to be given; nothing
is assumed about where maps live. It is created when it does not exist.

The session is called `hmap-<directory name>`. Its first tab is the map, its second the
agent that writes pages: Claude, on the hobby account or on the one `--profile` names, or
with `--agent vibe` Mistral Vibe, which has only the hobby home. Vibe has no system prompt
to append to, so the standing instructions Claude gets that way are the start of Vibe's
first prompt. When the map has no `index.md`, the agent starts by writing it, and the
viewer stays empty until the page is there.

Without `--profile` and `--agent` the session runs on the account recorded in the map, or on the
hobby account when none is.

A second `hmap` on the same directory attaches to the session; with another map, another
account or another agent it is refused until the running session is ended.

## Keys

| key | does |
| --- | --- |
| `ü` / `ä` | to the previous / next heading, box or link; scrolls through text without one |
| `#`, `enter` | follow: a code link opens in `hx`, a page link opens the page, a box goes to the section of the same name |
| `ö` | back to where you were |
| `e` | expand the selected heading or box; on a link, the section it is in |
| `r` | have Claude refresh every page that is behind the code |
| `s` | list the sections of this page |
| `p` | list all pages |
| `S` | list the names in the code that the pages link to; a name goes to its place on the page |
| `n` | open the page Claude just finished |
| `Ü` / `Ä`, `space`, `PageUp` / `PageDown` | scroll |
| `g` / `G` | top / end |
| `q` | close the viewer |

The arrow keys work like `ü ä ö #`, and a click selects or follows.

In a list, typing narrows it, the up and down arrows move, `enter` jumps and `esc`
closes. `ü ä ö #` are text there. `ö` leads back from a jump.

**hx** opens to the right of the map on the first code link; later links go to that same
pane, whatever mode it is in. **Expanding** works while Claude is still on an earlier
request: it takes them in order.

## The list of maps

`hmap list ~/Notes/maps --projects ~/fun_repos` lists the maps in `~/Notes/maps`, one directory
each. Beside the list it shows what is known about the selected one: the code directory and the
account, how many pages, when it was created, the commit it was checked at and how many commits
ago that was, whether its session is open, which pages are behind and why, and the pages under
the ones they expand. The list keeps itself current.

| key | does |
| --- | --- |
| `ü` / `ä` | to the previous / next map |
| `enter`, `#` | open the map in its session; outside zellij, detaching leads back to the list |
| `r` | have the agent refresh the map, or write its first page when it has none |
| `R` | refresh every map that is behind |
| `d` | read the map against a branch, see below |
| `x` | on a branch, twice: delete the notes on it; the branch stays |
| `n` | make a map: pick a directory in one of the `--projects`, or type a path |
| `c` | say which directory the map describes, and its account |
| `Ü` / `Ä`, `space`, `PageUp` / `PageDown` | scroll the details |
| `q` | close the list |

A click selects a map and a second one opens it. While picking a directory, `tab` changes the
account: hobby, work or vibe.

**A refresh from the list runs in the background**, one agent per map, without a terminal and
without asking. Claude may read, run `git diff`, `log` and `show` and the checker, and edit files
in the map; anything else is refused. The run goes on when the list is closed, and a list started
later shows it. When the agent ends without having done all of it, the map reads `agent stopped`,
with the last lines it printed; `r` asks again.

**What a map is of** is in `map.json` beside its pages: the code directory, relative to the home
directory, and the account. `hmap <dir> --map <location>` writes it when it is missing. A map
without one reads `no code dir` until `c` names it.

## Reading a map against a branch

`d` in the list points the selected map at a worktree of its repository, which an aspect has
too, or at an open pull request. What is picked becomes a row under the map, and an agent
writes notes on what it changes in the background. The map still reads as main; its pages are
never changed.

**The picker shows tasks as `hdash` does**: one card per task with its title, topic, last
activity and session, the line it waits on, and its aspects with kind, state and goal, in the
order of `hdash`. A finished aspect that is not checked out is left out. What is not checked out
and has no open pull request is dim and cannot be picked. Worktrees and pull requests that belong
to no task come last.

| key | does |
| --- | --- |
| `ü` / `ä`, `Ü` / `Ä`, `PageUp` / `PageDown` | move |
| `enter`, `#` | read the map against what is selected |
| `/` | filter by text: `enter` keeps it, `esc` clears it |
| `d` | show finished tasks too |
| `b` | show the backlog instead |
| `esc`, `ö`, `q` | close |

The chips under them narrow the cards by state and by session, with a click. Chips of one group
are alternatives. A click on a row selects it, a second one picks it.

**In the viewer** a note stands in a coloured band under the section it is about: green `+` for
new, yellow `~` for changed, red `-` for removed. Headings and boxes carry the same sign and
colour. The index page starts with what the branch does and ends with what no section covers,
`Not on the map`. Until the notes are written the signs are there already, on every section that
links to code that changed.

| key | does |
| --- | --- |
| `c` / `C` | to the next / previous change, across pages |
| `a` | notes off and on |
| `#` on a link in a note | open the branch's code in `hx`, main's for what the branch removed |
| `d` | the git difference of the files the section links to, all of it when nothing is selected; `q` closes it |
| `e` | ask about the section and what changes there; the answer is kept with the notes, not with the map |
| `r` | have the notes written again once the branch has moved on |

**Compared** is the last commit the branch shares with main with the worktree as it is on disk,
uncommitted and untracked files included. A pull request is compared at its last commit, also
when its base is another branch; its code is unpacked into `~/.cache/hmap`. An open list asks
GitHub every five minutes whether the pull requests in it moved on, merged or closed.

A diff is a directory `<location>/diffs/<name>/`:

- `diff.json`: what it points at.
- `notes.md`: the summary, then one section for each note, called `<sign> <page>.md#<heading or
  box>`, or `<sign> <name>` for what no section covers. `commit` is a fingerprint of the
  difference the notes were written for.
- `+<name>.md`: a page asked for with `e`.

## Staying up to date

Every page records the commit of the code it was last checked against. A page is **behind**
when, since that commit,

- a file or directory it links to was changed by a commit,
- for `index.md` also when files were added or removed anywhere in `<dir>`,

or when a code link leads nowhere, or the page names no commit this repository has. Outside
a git repository only the dead links count. Uncommitted changes never do.

The footer counts the pages that are behind, the page itself says why, and the list of pages
marks them; a commit made while the viewer is open shows up by itself. `r` sends all of them to
Claude in one request. It edits the pages in place, keeps what still holds, adds new parts of
the code to `index.md`, and records the new commit also on a page that needed no change.
Nothing is refreshed without being asked for.

## Pages

A page is `<location>/<name>.md`.

- `[label](src/city.rs#candidate)` links to code, relative to `<dir>`. The name is looked
  up when the link is followed, so it survives lines moving. Without `#name` the file
  opens at its top. A link that no longer leads anywhere is drawn struck out.
- `[[name]]` or `[[name|label]]` links to a page.
- Front matter: `title`, `created` and `commit`, the commit the page was last checked against; on an expansion also `expands: index.md#Concept`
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
  still appears, without the note that it is being written. When Claude stops before a refresh
  is done, `r` asks for those pages again only in a viewer started anew.
- Any change to a linked file puts a page behind, also one that changes nothing the page says.
- When the account does not trust `<dir>` or `<location>` yet, Claude first asks about it in
  its tab, and writes nothing until that is answered.
- The first page is asked for when the session starts. When Claude stops before writing it,
  the claude tab is where to carry on; ending the session and starting it again asks anew.
- Vibe cannot be held to the map's directory: in a background run it goes by its own judgement of
  what is safe (`--smart-approve`).
- The list has no key to stop a background run, and does not know of a refresh asked for in a
  map's session.
- A name that no page links to is not in the list of names.
- Tasks are known only for repositories under `~/fun_repos`; elsewhere the picker lists worktrees
  and pull requests.
- A session that stopped without saying so reads `busy` in the picker, where `hdash` notices.
- Any change to the difference makes its notes read as written for an earlier one, also a change
  that no note is about.
- The colours of the notes are made for a dark terminal.
- Characters wider than one cell shift a diagram's borders.
