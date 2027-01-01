# hobby-tooling

Claude Code tooling for hobby projects, on a private account separate from work.

Adapted from the `julian-*` tools in my work tooling repo, restructured for
single-repo tasks: the project comes first in the path and the repo level is gone.

```
~/fun_repos/<project>                      main checkout
~/fun_worktrees/<project>/<topic>/<task>   the worktree itself
hobby-mimisbrunnr/notes/<project>/<topic>/<task>   notes for that task
```

## Install on a new machine

```bash
git clone git@github.com:julianbieber/hobby-tooling.git ~/fun_repos/hobby-tooling
cd ~/fun_repos/hobby-tooling
just bootstrap       # or: just bootstrap-full  (adds the Rust builds + MCPs)
chobby               # then /login with the private account
```

`bootstrap` is idempotent — re-run it any time. It checks dependencies, clones the
notes repo, sets the per-repo git identity, links everything into `~/.claude-hobby`
and `~/.config`, and adds the `use` lines to `config.nu`. Optional pieces are skipped with a named reason rather than failing.

The `/login` is the one step that can't be scripted.

```bash
just doctor          # what's wired, what isn't, and the command to fix each gap
just --list          # every recipe
just uninstall       # remove the symlinks (keeps your login and repos)
```

### Overrides

Nothing is hardcoded to one machine. Two environment variables change where a
recipe clones from:

| | |
|---|---|
| `HOBBY_NOTES_REMOTE` | where `clone-notes` clones from |
| `BEVY_ASSET_LSP_REMOTE` | where `install-lsps` clones `bevy_asset_lsp` from |

### What needs the work machine

Nothing. A machine with only this repo can build the whole setup.

**HMML** doesn't. `.hmml` gets its language server and diagnostics from here, and
its syntax highlighting from the Helix fork, which carries the grammar with its C
parser committed.

**The language servers** don't. `claude-lsp`, `claude-skills-lsp`,
`treesitter-class-lsp` and `path-lsp` are vendored into `lsps/`, so
`just install-lsps` builds them anywhere. `claude-skills-lsp` resolves
`$CLAUDE_CONFIG_DIR` before `~/.claude`, so the one binary indexes the hobby skills
in a hobby session and the work ones otherwise.

**The MCP servers** don't. `just-mcp`, `lsp-mcp`, `tree-extract`, `session-mail` and `hwt` are in
`mcps/`, so `just install-mcps` builds and registers them rather than skipping the
missing binaries by name. The work-only servers (db, jira, experts) are deliberately
absent — see `AGENTS.md` for why each one doesn't apply here.

The two vendored sets differ in one respect, on purpose:

- **Language servers keep their upstream names.** One Helix and one `languages.toml`
  serve both accounts, so a second name would run a second server on every buffer
  rather than isolate anything. Building from here therefore replaces any build from
  the work checkout, and the two copies drift.
- **MCP servers are `hobby-`-prefixed** — package, lib and binary. Each account has
  its own MCP registry, so there is nothing to collide over and a prefix buys real
  separation: `chobby` runs `hobby-just-mcp` / `hobby-lsp-mcp` /
  `hobby-tree-extract-mcp` while a bare `claude` keeps `just_mcp` / `lsp-mcp` /
  `julian-tree-extract-mcp`. Both live in `~/.cargo/bin` and neither overwrites the
  other. The registered *server* names stay unprefixed, so `mcp__tree-extract__*`
  resolves on either account.

### Reading the conversation with ctrl-g

**ctrl-g** in Claude Code or Mistral Vibe opens `$EDITOR` on the prompt buffer. With
`EDITOR=hx-claude` it opens the conversation so far beside it, so you can read
what just happened while writing the next prompt.

The `claude-conversation` hook rewrites
`/tmp/claude-conversation-$ZELLIJ_SESSION_NAME-p$ZELLIJ_PANE_ID.md` after every tool call and at
the end of every turn; `hx-claude` vsplits it next to the prompt buffer, at its
last line. Both halves ship here (`hooks/claude-conversation/`, `bin/hx-claude`),
so this works on a machine that has only this repo. `just doctor` names either
half if it's missing, and warns if `$EDITOR` doesn't point at the wrapper — the
one part that lives in your shell profile rather than in this repo.

### Helix

Nothing here builds or configures Helix. The fork (`julianbieber/helix`, branch
`custom`) owns its `languages.toml`, the `.hmml` / `.hstruct` / `.hresearch`
grammars and their queries, and the recipes that install them: `just install`,
run in that checkout, builds `hx`, copies the config to `~/.config/helix/` and
builds the grammars. This repo only provides the language servers that config
names.

## What's Here

| | |
|---|---|
| `hwt` | Worktree + task management (nushell). `hwt new`, `go`, `tree`, `done`, `block`, `rm`, `restore` |
| `hcdev` | Zellij dev sessions with Helix + Claude side by side, on the hobby account |
| `chobby` | Bare `claude` on the hobby account |
| `hherd` | A project in herdr: one coordinator to talk to, parallel workers it hands tasks to |
| `hx-claude` | `$EDITOR` for ctrl-g — Helix on the prompt buffer, conversation in a vsplit |
| `hdash` | Bevy dashboard over every task in the notes tree — the issue it records, its worktree, PRs, done. One card per piece of work |
| `hobby-mml-lsp` | HMML language server, routed to `.hmml` review deltas by file type |
| 4 vendored LSPs | `claude-lsp`, `claude-skills-lsp`, `treesitter-class-lsp`, `path-lsp` — buildable without the work checkout |
| `hmail` | Mail between the sessions of a task, and a mail to yourself once a command succeeds |
| 28 skills | For Claude and Vibe: task loop (journal, resume, aspect, triage, reflect), HMML delta extract, comment review, PR + task-build, issues in the notes |

## Account Separation

`CLAUDE_CONFIG_DIR=~/.claude-hobby` isolates login, MCPs, settings, skills, and
history. `chobby` and `hcdev` set it; a bare `claude` is always the work account.

## Related

- [`hobby-mimisbrunnr`](https://github.com/julianbieber/hobby-mimisbrunnr) — the notes repo this writes into
