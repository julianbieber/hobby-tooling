# hdash

| Field        | Value                                                       |
| ------------ | ----------------------------------------------------------- |
| Type         | terminal app (ratatui)                                      |
| Binary       | `hdash`                                                     |
| Owner        | @julianbieber                                               |
| Dependencies | `hwt`/`hcdev` on PATH, alacritty, nushell, `gh` (authenticated, for PR status), `xdotool` + `zellij` (for Focus/Attach) |
| Status       | experimental                                                |

## Description

A terminal dashboard of every hobby work item: **one card per task in the notes repo**,
wherever it sits in the lifecycle. A task nobody has started, the worktree it became,
the PRs that came out of it, and the day it was marked done are all the same card.

The card's headline is the `title:` in the task's `issue.md` frontmatter (what
`/issue-create` writes), falling back to the task name.

`hdash` runs in the terminal it is started from. Started without one (from a launcher), it
re-runs itself in a fullscreen Alacritty window titled and classed `hdash`. Warnings go to
`$XDG_CACHE_HOME/hdash/hdash.log` (default `~/.cache/…`), never onto the screen.

### Mouse and keys

Every button and chip works by click, as do the project rows, the PR and aspect lines and a
card's body, which selects the card. The wheel scrolls the sidebar or the list under the
pointer; the control under the pointer is drawn reversed.

| Key | Does |
| --- | --- |
| `q` / `Ctrl-C` | quit (`Ctrl-C` also while typing in the filter field) |
| `↑` `ü` / `↓` `ä` | select the previous / next card; `PgUp` / `PgDn` by a screen |
| `←` `ö` / `→` `#` | move along the selected card's buttons, then its todo toggle, PR toggle, PR lines and aspects |
| `Enter` / `Space` | press the focused control (a newly selected card starts on its primary button) |
| `/` | focus the project filter field |
| `a` | switch the agent the selected card's launch buttons start, Claude ↔ Vibe |

While the field is focused every printable key, `q ö ä ü #` included, is typed into it;
`Backspace` deletes, pasted text lands in it, `Enter` scopes the list to the top-ranked
project, `Esc` empties it and lets go.

## The card is a lifecycle, and the primary button is the next step

| Stage | Condition | Primary button |
| --- | --- | --- |
| not started | `task.json`, no worktree, and no branch of that name in the main checkout | **Start task** — `hwt restore` then `hcdev wt` |
| active | a live worktree | **Focus** / **Attach** / **Open hcdev** |
| removed | worktree gone, branch and notes kept | **Restore** — `hwt restore` then `hcdev wt` |
| done | `done` in `task.json` | **Open hcdev** (and **Reopen**) |

Plus, as they apply: **Done**/**Reopen**, **Backlog**/**Unbacklog**, **Terminal**,
**Notes**, **Hide**.

**Focus** when an Alacritty window (class `Alacritty`) already shows the
task's zellij session: the click activates it, so leftwm switches to its tag. **Attach** when
the session runs without a window, **Open …** when it does not run or the probe cannot (no
`xdotool`/`zellij`); both open a terminal running `hcdev`, which attaches or starts it. The
label comes from a 2-second probe; the click looks the window up again, and a second launch of
the same task within 5 seconds is ignored. Task, project and topic reach the launched nu as
`HDASH_TASK`/`HDASH_PROJECT`/`HDASH_TOPIC`, never inside the script text.

**Coordinator** appears in the header once a project with a checkout is selected in the
sidebar. It opens a terminal running `hherd start <project> --attach`: herdr, at the project's
coordinator, which is started when it does not run.

**Claude mode** sits beside the primary button whenever that button would start a session —
*not started*, *removed*, and **Open hcdev** — and starts it with `hcdev wt --claude`: every
tab is Claude beside `htab`, the overview of that tab's task or aspect, with no editor pane.
The primary button starts the editor mode. A running session keeps the mode it was started
in, so **Focus** and **Attach** have no second button.

The agent is a second choice beside the mode. `a` switches the selected card between Claude
and Mistral Vibe; with Vibe its launch buttons read **… · Vibe** and **Overview · Vibe**, and
add `--agent vibe` to `hcdev wt`. The choice is held per card in memory, starts as Claude,
and is lost with the dashboard; a running session keeps the agent it was started with.

*Not started* and *removed* run the same command: `hwt restore` re-creates a worktree on
its existing branch, and creates the branch from the main checkout's `HEAD` when there is
none. The branch check is one `git for-each-ref` per project with a worktree-less task,
during the scan; a checkout that cannot be read leaves its tasks at *removed*.

## A task exists because the notes repo says so

`notes/<project>/<topic>/<task>/task.json` is what makes a task, and the only thing that
does. `~/fun_worktrees` is not enumerated: it answers `present`, and nothing else.

| | source | answers |
| --- | --- | --- |
| a task exists | `notes/P/T/TASK/task.json` | which tasks there are |
| a task is checked out | `~/fun_worktrees/P/T/TASK` | `present` — Active vs Removed / Not started |
| a task was ever started | a branch named after it in `~/fun_repos/P` | Removed vs Not started |
| a task is done / blocked | `task.json` | the badges and the sort rank |
| a blocking PR's state | `gh`, every 5 minutes until it merges or closes, written to `task.json` | `ready · PR merged`, `blocked · PR closed` |
| an item is backlogged | `task.json` | which list mode shows it |
| what the work *is* | `notes/P/T/TASK/issue.md` | the card's title |

A worktree with no `task.json` behind it is an **orphan**, and gets no card: the list is the
notes repo and nothing else. `hwt orphans` lists them from the CLI.

`hwt` applies the identical rule (`known-tasks` reads the notes tree), so `hwt list | length`
and the dashboard's task count agree.

TODO(jb-doc): why the notes repo, and not the worktree tree, is the thing that decides

## Order and filters

The list is **flat and globally sorted**, with project and topic printed on the card.
Rank, then most recent activity, then name:

```
0  open task whose Claude session is idle   5  task active
                                            6  task blocked
2  task, block lifted ("ready")             7  task not started
3  task active, PR awaiting review          8  task removed-but-remembered, or a coordinator
4  task whose Claude session is busy        9  task done
```

**Show done** is off by default: done tasks outnumber open ones ~25:1 and would swamp the
list. **Show backlog** switches the list: off, backlogged open work is hidden; on, only
backlogged items that are not done are shown. The **Backlog** button writes `backlog` into
`task.json`, after `blocked`, in the same key order `hwt` writes.

A **fuzzy filter** field above the project list narrows the sidebar as you type, matching a
project's name or the name or title of any task in it, best match first, smart-case. The
selected project always stays listed, and a project whose count is 0 is left out unless the
field has text. The query is transient.

A **chip bar** under the header narrows the list: **State** (ready, blocked, not blocked, not
started, removed), **PR** (awaiting review), **Repos** (dirty), **Phase** (every
`/task-build` phase some task's `build-task.json` records, plus no phase),
**Active** (today, 7 days, older) and **Session** (busy, idle, no session). Chips in one group
are alternatives; groups combine with AND. Each chip shows how many items the list would have
with it on; a chip that would match nothing is hidden unless it is on, and **clear** turns
them all off. Chips live in memory.

## Live plan

A task whose `build-task.json` carries a `todo` list or a `waiting_on` line gets one more
card line: **`▸ Todo (3/7)`** with the active step beside it, and **`waiting: <line>`** in
amber while a gate holds. Clicking the toggle (or focusing it and pressing `Enter`) expands
the whole list — `✓` done, `▶` active, `○` pending, `✗` dropped. `/task-build`
writes both fields; a dropped item counts as done. It is the hobby half of the
work `wt-overview`'s flow line, without work's flow aspects: a second PR here is a code
aspect, which the card already lists.

A task with aspects lists them under **`Aspects (n)`**, one line each:
`⌕ <name> · <kind> · <state> · <goal>`, green once the state is `reported` or `done`. Kind
and state come from `notes/…/<task>/aspects/<name>/aspect.json`. Clicking a line starts the
aspect when it is not checked out yet (`hwt aspect start`), then opens it as a tab in the
task's session (`hcdev tab`): with the session's window on screen the tab is opened
without a terminal and the window focused; otherwise a terminal starts or attaches the
session with the tab.

## Session state

A card whose task has a live agent session, Claude or Vibe, shows **`idle 12m`** in amber while it waits on
you, or **`busy 3m`** while it works; the header counts the open tasks waiting on you. The
state comes from the [`session-state`](../../hooks/session-state/README.md) hook, re-read
every second; under Vibe the hook runs through [`vibe-adapter`](../../hooks/vibe-adapter/README.md)
and its process is `vibe-rs`. Every agent process of the hobby account counts — a plain hcdev pane or an
aspect's tab — matched to a task by the worktree its directory
lies in, else by its zellij session name (from `hcdev.nu`'s `hcdev-session-names`); the
newest live record per task decides. A session busy for 30 seconds whose `claude` process used
under 60 CPU ticks over that window reads idle since its last hook event.

An aspect's Claude runs in a tab of its task's session and shares its session name, so
a record whose directory lies in an aspect worktree (`~/fun_aspects/…/<task>/<name>`) is
matched to that aspect first: its badge sits on the aspect's line, not on the card header. For
ordering, the chips and the header count a task's aspects count with it — an aspect waiting on
you makes the task idle.

The sidebar lists the projects with a `notes/<project>/` directory — an upstream clone
under `~/fun_repos` with no notes gets no row. Counts ignore the project selection and session hides (a dismissal should not make a
project's total drop) but do honour the toggles, so a project's badge can exceed the
number of its cards visible under "All".

## Pull — the one thing here that writes to a repo

Each project's sidebar row carries a **Pull** button that runs `git pull --ff-only` in
that project's main checkout (`~/fun_repos/<project>`), in the background. Not on the
"All" row, and not on a project with no checkout at `~/fun_repos/<project>`.

`--ff-only` is the whole safety story. A diverged or dirty checkout is **refused**, with
git's own reason on a line above the item list, rather than silently growing a merge
commit or dropping an editor onto a terminal nobody is watching. Credential prompting is
turned off (`GIT_TERMINAL_PROMPT=0`, ssh `BatchMode`) for the same reason: a prompt would
otherwise hang a pool thread for the rest of the session.

While a pull runs the button becomes a `…`, so there is nothing to click twice. The
outcome — `pulled 3 commits`, `already up to date`, or `pull failed: <reason>` — is a
line at the top of the item list, shown whichever project is selected, because the button
that started it is visible from every project. Successes fade after ten seconds;
failures stay until the next pull or **Refresh**.

Worktrees are untouched. This pulls the checkout a `hwt new` branches *from*, not the
branch you are working on.

## Fetching

Every read runs in the background, on a small job pool (git, `gh`, pull) or its own thread
(the fingerprint and rescan, the window probe):

| | key | scope | refresh |
| --- | --- | --- | --- |
| git status | (task, repo path) | every present task | every 10 s for open tasks, and for repos a rescan newly found |
| PR status (`gh pr view`) | (task, PR URL) | items passing the project, done, backlog and hide filters, whatever the chips | open, draft and unknown every 5 min |
| pull (`git pull --ff-only`) | project | clicked projects only | on click |
| model | — | the notes and worktree trees | rescan when their fingerprint moves (every 2 s) |

The fingerprint is the mtimes of the project, topic and task dirs of both trees and of each
notes task's `task.json`, `prs.json`, `build-task.json`, `issue.md`,
its `aspects/` dir and each aspect's `aspect.json`. A rescan is merged in: git status carries over by repo path and PR state by URL,
so a background update never resets a card to loading, and nothing is redrawn when nothing
changed. **Refresh** un-hides the cards and rescans in the background, keeping the cards
until it lands.

The PR cache holds only **merged/closed** statuses — the states that can never change
— in `~/.cache/hdash/pr-status.json`, falling back once to `hwt-overview`'s old path
so the rename does not cost a re-query of every merged PR. **Refresh** re-queries but keeps
the cache; **Clear cache** wipes it so merged/closed PRs are checked again too.

Every string read from a file, `git` or `gh` loses its control and invisible characters
before it is drawn.

## Install

```bash
just install-dash     # from ~/fun_repos/hobby-tooling
hdash
```

If a machine still has the retired binaries on `PATH`:

```bash
cargo uninstall hwt_app issues_app
```

During development:

```bash
just run            # dev profile, in this terminal
just run-release
just test
just shot           # screenshot the app in an Alacritty window (needs xdotool + imagemagick)
```

## htab — the overview pane of a Claude-mode tab

`htab` (`crates/htab`, installed by `just install-dash`) runs in the right pane of every
Claude-mode tab and shows the task or aspect whose worktree it runs in — never the whole
task's other aspects. Everything is read from the notes on disk, once a second; nothing asks a
model or the network.

| Section | Source |
| --- | --- |
| header | the name; `aspect.json` `kind` and `state`; `build-task.json` `phase` and how long since `phase_since` |
| `⏸` line | `build-task.json` `waiting_on` |
| PR, plan | `aspect.json` `pr` (an aspect) or `prs.json` (a task); `build-task.json` `plan`, else the newest `plan-*.md` |
| Why / What / Done when / Out of scope | the aspect's `brief.md` sections of those names (`Why the task needs it`, `Goal` or `Question`) |
| Issue / Brief | a task's `issue.md` without its `## Progress`, else the `build-task.json` brief |
| To do / Done | `build-task.json` `todo`: open steps first, then done and dropped |
| Outcome, Open items | `aspect.json` once the aspect has finished |

A click on a PR row opens it in Firefox; on the plan row, opens it in Helix in a floating pane
of the session. `j`/`k`, the wheel, `space`/`b` and `g`/`G` scroll, `r` reloads, `q` quits.

It also names its own tab `<name> · <phase>` (the aspect's `state` when no pipeline has run),
renaming it as the phase moves. `hcdev tab` finds a tab by `<name>` or `<name> · …`, and
tells a running session's mode by a pane named `overview`, so an aspect tab opened into a
Claude-mode session gets the same panes.

`htab --print <width>` renders once to stdout; `--scope <project>/<topic>/<task>[/<aspect>]`
names the scope instead of the current directory.

## Layout

```
crates/hwt_core      — paths, detached spawning, the job pool, interval timer, file log,
                       fuzzy ranking, text cleaning, date/time helpers
crates/hdash_app     — app (terminal shell), view/{mod,draw,input} (the dashboard),
                       model/{task,project,item,launch,pull}, refresh, session, focus,
                       facets, widgets, hits
crates/htab          — the Claude-mode overview pane: scope, overview, view, zellij
```

## Known Limitations

- Below 76 columns or 12 lines only a "terminal too small" line is drawn.
- The filter field takes typing, `Backspace` and paste only — no cursor movement.
- A terminal does not report the pointer leaving the window, so the last hovered control
  stays highlighted until the pointer moves onto something else.
- Session names come from `~/.config/nushell/hcdev.nu`; when it is missing or predates
  `hcdev-session-names`, cards fall back to the unclamped `hcdev-P-T-TASK`, which is the
  same name for every task short enough not to need clamping.

- Launch actions assume alacritty + nushell with `hwt.nu`/`hcdev.nu` loaded.
- **Start task** and **Restore** run `hwt restore`, which needs the project's main
  checkout at `~/fun_repos/<project>`.
