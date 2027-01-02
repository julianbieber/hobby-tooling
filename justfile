# hobby-tooling — install the hobby Claude setup
#
# Fresh machine:  just bootstrap
# Existing one:   just doctor    then whatever it reports
#
# Every recipe is idempotent and independently re-runnable. `ln -sf` replaces stale
# symlinks but NOT regular files — if a target already exists as a real file, remove
# it first.

# The MAIN checkout, even when this justfile is invoked from a worktree.
#
# Every install-* recipe symlinks into ~/.claude-hobby and ~/.config. Those links
# must point at the main checkout: a worktree is deleted by `hwt rm`, which would
# leave the whole installation dangling — every skill, every hook, chobby, the lot.
# `git rev-parse --git-common-dir` reports the main repo's .git from inside any
# linked worktree, so its parent is the main checkout. Falls back to the invocation
# directory when this isn't a git repo at all (e.g. an extracted tarball).
REPO_ROOT := ```
    if root=$(git rev-parse --git-common-dir 2>/dev/null); then
        case "$root" in /*) ;; *) root="$PWD/$root" ;; esac
        cd "$(dirname "$root")" && pwd
    else
        pwd
    fi
    ```

CONFIG_DIR := env('HOME') / '.claude-hobby'
NU_DIR     := env('HOME') / '.config/nushell'
ZJ_DIR     := env('HOME') / '.config/zellij'
ZJ_LAYOUTS := ZJ_DIR / 'layouts'
BIN_DIR    := env('HOME') / '.local/bin'
FUN_REPOS  := env('HOME') / 'fun_repos'
NOTES_DIR  := env('HOME') / 'fun_repos/hobby-mimisbrunnr'
LSP_REMOTE := env('BEVY_ASSET_LSP_REMOTE', 'ssh://git@codeberg.org/julianbieber/bevy_asset_lsp.git')
# Overridable so a fork, a rename, or a local clone can be used instead.
NOTES_REMOTE := env('HOBBY_NOTES_REMOTE', 'git@github.com:julianbieber/hobby-mimisbrunnr.git')
GIT_NAME   := 'julianbieber'
GIT_EMAIL  := 'julian.bieber.1992@gmail.com'

# List all recipes
default:
    @just --list

# ---------------------------------------------------------------------------
# Fresh-machine entry point
# ---------------------------------------------------------------------------

# Everything a new machine needs, in dependency order. Safe to re-run.
bootstrap: preflight clone-notes git-identity bootstrap-config install-chobby install-hresearch install-conversation install-shell wire-nushell install-hooks install-skills install-claude-md
    @echo ""
    @echo "════════════════════════════════════════════════════════════════"
    @echo "Core install done. One manual step remains — the login is"
    @echo "interactive, so it cannot be scripted:"
    @echo ""
    @echo "    chobby          then  /login   with your private account"
    @echo ""
    @echo "Then, optionally:"
    @echo "    just install-mcps      the general-purpose MCP servers (Rust build)"
    @echo "    just install-dash      the hdash work dashboard (Rust build)"
    @echo "    just install-atlas     the Bevy app atlas (Rust build)"
    @echo "    just install-hlib      the research library TUI (Rust build)"
    @echo "    just install-hmap      the repo map viewer (Rust build)"
    @echo "    just install-mml       forked HMML language server (Rust build)"
    @echo "    just install-struct    HSTRUCT structure checker + server (Rust build)"
    @echo "    just install-research  .hresearch link-opening language server (Rust build)"
    @echo "    just install-lsps      the hobby language servers Helix references"
    @echo "    just install-theme     the leftwm theme"
    @echo "    just install-vibe      Mistral Vibe as the second agent (after install-mcps)"
    @echo ""
    @echo "hx itself, its grammars and its config are installed from the Helix"
    @echo "checkout:  just install   (run there, not here)"
    @echo ""
    @echo "Check the result any time with:  just doctor"
    @echo "════════════════════════════════════════════════════════════════"

# Bootstrap plus every optional Rust build and the MCP servers.
bootstrap-full: bootstrap install-mcps install-dash install-atlas install-hlib install-hmap install-mml install-struct install-research install-lsps
    @echo "Full install done. Still need: chobby, then /login."

# Say so when invoked from a worktree — the install still targets the main checkout,
# and silently doing that would be worse than mentioning it.
[private]
_root-notice:
    #!/usr/bin/env bash
    if [ "$PWD" != "{{REPO_ROOT}}" ]; then
        echo "  note: invoked from $PWD"
        echo "        installing from the main checkout {{REPO_ROOT}} — symlinks must not"
        echo "        point into a worktree, since \`hwt rm\` would delete it."
    fi

# Check this machine has what the install needs
preflight:
    @"{{REPO_ROOT}}"/scripts/preflight.sh

# ---------------------------------------------------------------------------
# Repos + identity
# ---------------------------------------------------------------------------

# Clone the notes repo beside this one if it isn't there yet
clone-notes:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -d "{{NOTES_DIR}}/.git" ]; then
        echo "  notes repo already at {{NOTES_DIR}}"
    else
        mkdir -p "{{FUN_REPOS}}"
        echo "  cloning {{NOTES_REMOTE}} into {{FUN_REPOS}}"
        git clone "{{NOTES_REMOTE}}" "{{NOTES_DIR}}"
    fi
    mkdir -p "{{NOTES_DIR}}/notes" "$HOME/fun_worktrees"

# The GLOBAL git identity is the work one, so without this hobby commits land under
# the work email — exactly the leak a separate account is meant to prevent.

# Set the personal git identity on both hobby repos
git-identity:
    #!/usr/bin/env bash
    set -euo pipefail
    cat > "$HOME/.gitconfig-hobby" <<EOF
    [user]
    	email = {{GIT_EMAIL}}
    	name = {{GIT_NAME}}
    EOF
    git config --global includeIf."gitdir:$HOME/fun_repos/".path "$HOME/.gitconfig-hobby"
    git config --global includeIf."gitdir:$HOME/fun_worktrees/".path "$HOME/.gitconfig-hobby"
    echo "  includeIf: ~/fun_repos, ~/fun_worktrees -> ~/.gitconfig-hobby"

    fixed=0
    for r in "{{FUN_REPOS}}"/*/ "{{REPO_ROOT}}" "{{NOTES_DIR}}"; do
        [ -e "$r/.git" ] || continue
        [ "$(git -C "$r" config --local user.email 2>/dev/null || true)" = "{{GIT_EMAIL}}" ] && continue
        git -C "$r" config user.name  "{{GIT_NAME}}"
        git -C "$r" config user.email "{{GIT_EMAIL}}"
        fixed=$((fixed + 1))
    done
    echo "  local identity set on $fixed repo(s)"

# ---------------------------------------------------------------------------
# Claude config dir
# ---------------------------------------------------------------------------

# Create ~/.claude-hobby and link the settings + account CLAUDE.md into it
bootstrap-config: _root-notice
    @mkdir -p "{{CONFIG_DIR}}/commands" "{{CONFIG_DIR}}/hooks" "{{CONFIG_DIR}}/agents" "{{CONFIG_DIR}}/skills"
    @ln -sf "{{REPO_ROOT}}/settings/hobby.settings.json" "{{CONFIG_DIR}}/settings.json"
    @ln -sf "{{REPO_ROOT}}/dotfiles/claude-md/hobby.CLAUDE.md" "{{CONFIG_DIR}}/CLAUDE.md"
    @echo "  config dir ready: {{CONFIG_DIR}}"

# The `chobby` wrapper — bare claude on the hobby account — `happ`, which
# starts and stops the app a task session runs, and `hrun`, which types a
# command into the editor-mode `run` pane, and `hherd`, which runs a project's
# coordinator and workers in herdr
install-chobby: _root-notice
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p "{{BIN_DIR}}"
    ln -sf "{{REPO_ROOT}}/bin/chobby" "{{BIN_DIR}}/chobby"
    echo "  linked chobby -> {{BIN_DIR}}/chobby"
    rm -f "{{BIN_DIR}}/hauto" "{{BIN_DIR}}/haspect"
    ln -sf "{{REPO_ROOT}}/bin/happ" "{{BIN_DIR}}/happ"
    echo "  linked happ -> {{BIN_DIR}}/happ"
    ln -sf "{{REPO_ROOT}}/bin/hrun" "{{BIN_DIR}}/hrun"
    echo "  linked hrun -> {{BIN_DIR}}/hrun"
    ln -sf "{{REPO_ROOT}}/bin/hherd" "{{BIN_DIR}}/hherd"
    echo "  linked hherd -> {{BIN_DIR}}/hherd"
    case ":$PATH:" in
        *":{{BIN_DIR}}:"*) ;;
        *) echo "  WARNING: {{BIN_DIR}} is not on PATH — add it or chobby won't resolve." ;;
    esac

# The conversation dumper is an ordinary hooks/*/hook.sh, so `install-hooks` links it
# like the other five and settings.json calls it by absolute path — there is no
# `claude-conversation-dump` on PATH to go missing, which is what broke this before.
# Only the ctrl-g WRAPPER has to reach ~/.local/bin, because $EDITOR names it.
#
# It keeps the upstream `hx-claude` name for the reason lsps/ keeps theirs: $EDITOR
# is one variable shared by both accounts, so a second name would isolate nothing.
# Installing from here therefore replaces any link from the work checkout — fine,
# since the script is account-agnostic (it keys off the zellij session, and hcdev-*
# can never collide with the work cdev-*).

# The `hx-claude` ctrl-g wrapper — opens the conversation beside the prompt buffer
install-conversation: _root-notice
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p "{{BIN_DIR}}"
    chmod +x "{{REPO_ROOT}}/bin/hx-claude"
    ln -sf "{{REPO_ROOT}}/bin/hx-claude" "{{BIN_DIR}}/hx-claude"
    echo "  linked hx-claude -> {{BIN_DIR}}/hx-claude"
    echo "  (the dump hook itself comes from \`just install-hooks\`)"
    if [ "${EDITOR:-}" != "hx-claude" ]; then
        echo "  NOTE: \$EDITOR is '${EDITOR:-<unset>}' — ctrl-g uses it, so set it to hx-claude:"
        echo "        nushell:  \$env.EDITOR = \"hx-claude\"   in ~/.config/nushell/env.nu"
    fi

# Hooks into the hobby config dir
install-hooks: _root-notice
    @mkdir -p "{{CONFIG_DIR}}/hooks"
    @find "{{CONFIG_DIR}}/hooks" -mindepth 1 -maxdepth 1 -xtype l -print -delete \
        | sed 's|^{{CONFIG_DIR}}/hooks/|  pruned stale hook: |'
    @for d in "{{REPO_ROOT}}"/hooks/*/; do \
        n=$(basename "$d"); \
        [ -f "$d/hook.sh" ] || continue; \
        chmod +x "$d/hook.sh"; \
        ln -sf "$d/hook.sh" "{{CONFIG_DIR}}/hooks/$n.sh"; \
        echo "  hook: $n"; \
    done

# Renaming a skill dir orphans its old symlink, which then lingers as a slash
# command pointing at nothing. `-xtype l` matches exactly the dangling links, so
# live commands are never touched.

# Skills as slash commands in the hobby config dir, and as Vibe's only skills when Vibe is installed
install-skills: _root-notice
    @mkdir -p "{{CONFIG_DIR}}/commands"
    @find "{{CONFIG_DIR}}/commands" -mindepth 1 -maxdepth 2 -xtype l -print -delete \
        | sed 's|^{{CONFIG_DIR}}/commands/||; s|\.md$||; s|/|:|g; s|^|  pruned stale skill: /|'
    @find "{{CONFIG_DIR}}/commands" -mindepth 1 -maxdepth 1 -type d -empty -delete
    @for d in "{{REPO_ROOT}}"/skills/*/; do \
        [ -f "$d/skill.md" ] || continue; \
        n=$(basename "$d"); \
        ln -sf "${d%/}/skill.md" "{{CONFIG_DIR}}/commands/$n.md"; \
        echo "  skill: /$n"; \
    done
    @if command -v vibe >/dev/null 2>&1; then "{{REPO_ROOT}}"/scripts/link-vibe-skills.sh; fi

# AGENTS.md for the worktree tree, which both agents read
install-claude-md: _root-notice
    @mkdir -p "$HOME/fun_worktrees"
    @"{{REPO_ROOT}}"/scripts/link-dotfile.sh "{{REPO_ROOT}}/dotfiles/claude-md/fun_worktrees.AGENTS.md" "$HOME/fun_worktrees/AGENTS.md"
    @if [ -h "$HOME/fun_worktrees/CLAUDE.md" ]; then rm "$HOME/fun_worktrees/CLAUDE.md"; fi
    @echo "  (~/CLAUDE.md stays the WORK file; the hobby account reads {{CONFIG_DIR}}/CLAUDE.md)"

# ---------------------------------------------------------------------------
# Shell + editor wiring
# ---------------------------------------------------------------------------

# Every link goes through link-dotfile.sh rather than `ln -sf`, because zellij's
# config.kdl is a real file on any machine the old home dotfiles repo set up, and
# `ln -sf` will not replace one. The helper moves it aside and says so.

# Symlink the nushell modules + zellij config, layout and notes tab
install-shell: _root-notice
    @"{{REPO_ROOT}}"/scripts/link-dotfile.sh "{{REPO_ROOT}}/dotfiles/nushell/hwt.nu"   "{{NU_DIR}}/hwt.nu"
    @"{{REPO_ROOT}}"/scripts/link-dotfile.sh "{{REPO_ROOT}}/dotfiles/nushell/hcdev.nu" "{{NU_DIR}}/hcdev.nu"
    @"{{REPO_ROOT}}"/scripts/link-dotfile.sh "{{REPO_ROOT}}/dotfiles/zellij/config.kdl" "{{ZJ_DIR}}/config.kdl"
    @"{{REPO_ROOT}}"/scripts/link-dotfile.sh "{{REPO_ROOT}}/dotfiles/zellij/layouts/hobby-dev.kdl" "{{ZJ_LAYOUTS}}/hobby-dev.kdl"
    @"{{REPO_ROOT}}"/scripts/link-dotfile.sh "{{REPO_ROOT}}/dotfiles/zellij/layouts/hobby-claude.kdl" "{{ZJ_LAYOUTS}}/hobby-claude.kdl"
    @rm -f "{{ZJ_LAYOUTS}}/hobby-auto.kdl"
    @"{{REPO_ROOT}}"/scripts/link-dotfile.sh "{{REPO_ROOT}}/dotfiles/zellij/layouts/notes-task.kdl" "{{ZJ_LAYOUTS}}/notes-task.kdl"
    @"{{REPO_ROOT}}"/scripts/link-dotfile.sh "{{REPO_ROOT}}/dotfiles/zellij/layouts/hlib.kdl" "{{ZJ_LAYOUTS}}/hlib.kdl"
    @"{{REPO_ROOT}}"/scripts/link-dotfile.sh "{{REPO_ROOT}}/bin/zj-notes" "{{BIN_DIR}}/zj-notes"
    @"{{REPO_ROOT}}"/scripts/link-dotfile.sh "{{REPO_ROOT}}/bin/zj-understanding" "{{BIN_DIR}}/zj-understanding"

# herdr's server as a user service on the hobby account, and its Claude integration; `hherd start` starts it
install-herdr: _root-notice
    @"{{REPO_ROOT}}"/scripts/link-dotfile.sh "{{REPO_ROOT}}/dotfiles/systemd/herdr-server.service" "$HOME/.config/systemd/user/herdr-server.service"
    @systemctl --user daemon-reload
    @settings=$(mktemp) && cp "{{CONFIG_DIR}}/settings.json" "$settings" \
        && { CLAUDE_CONFIG_DIR="{{CONFIG_DIR}}" herdr integration install claude; rc=$?; \
             cat "$settings" > "{{CONFIG_DIR}}/settings.json"; rm -f "$settings"; exit $rc; }

# The leftwm theme, as the one leftwm starts; takes effect at the next login or leftwm reload
install-theme: _root-notice
    @"{{REPO_ROOT}}"/scripts/link-dotfile.sh "{{REPO_ROOT}}/dotfiles/leftwm/forest" "$HOME/.config/leftwm/themes/current"

# Add `use hwt.nu *` / `use hcdev.nu *` to config.nu (idempotent)
wire-nushell:
    @"{{REPO_ROOT}}"/scripts/wire-nushell.sh

# ---------------------------------------------------------------------------
# Optional extras
# ---------------------------------------------------------------------------

# `mcps/` vendors the three general-purpose servers, for the same reason `lsps/` does:
# they used to be buildable only from the work checkout, which left a hobby-only
# machine with no MCPs at all.
#
# Unlike the vendored LANGUAGE servers, these are `hobby-`-prefixed all the way down —
# package, lib and binary — so the two accounts run genuinely separate builds:
#
#     chobby (~/.claude-hobby)  ->  hobby-just-mcp, hobby-lsp-mcp, hobby-tree-extract-mcp
#     claude (~/.claude)        ->  just_mcp,       lsp-mcp,       julian-tree-extract-mcp
#
# The lsps/ argument for keeping upstream names does not apply: there is one Helix
# and one languages.toml, but each account has its OWN MCP registry, so a second name
# isolates rather than duplicates. The PACKAGE rename is the load-bearing part —
# cargo tracks installs by package name, so a hobby build sharing the work package
# name would evict the work binaries from ~/.cargo/bin on every `cargo install`.
#
# The work-only servers are deliberately not here: db and jira are work systems, and
# experts needs a repo level under the task that this layout does not have.
#
# -s user is essential: the default `local` scope binds a server to the single
# directory it was added from, so hobby projects would see no MCPs at all. The
# remove-before-add is what lets this recipe REPOINT an entry that still names the
# work binary, rather than reporting "already registered" and leaving it stale.

# Make ~/.vibe the hobby Vibe home: hobby-* MCP servers, the hobby hooks and rules, and trust for the hobby trees
install-vibe: _root-notice
    @"{{REPO_ROOT}}"/scripts/install-vibe.sh

# Build + register the hobby MCP servers from mcps/ (chobby only; work claude untouched)
install-mcps:
    #!/usr/bin/env bash
    set -euo pipefail
    for d in just-mcp lsp-mcp tree-extract session-mail hwt-mcp; do
        echo "  building $d"
        cargo install --path "{{REPO_ROOT}}/mcps/$d" --locked
    done
    echo ""
    set +e
    add() {
        if command -v "$2" >/dev/null 2>&1; then
            CLAUDE_CONFIG_DIR="{{CONFIG_DIR}}" claude mcp remove -s user "$1" >/dev/null 2>&1
            CLAUDE_CONFIG_DIR="{{CONFIG_DIR}}" claude mcp add -s user "$1" -- "$2" >/dev/null 2>&1 \
                && echo "  $1 -> $2" || echo "  FAILED to register $1"
        else
            echo "  SKIP $1 — \`$2\` not on PATH (is ~/.cargo/bin on PATH?)"
        fi
    }
    add lsp-mcp      hobby-lsp-mcp
    add tree-extract hobby-tree-extract-mcp
    add just-mcp     hobby-just-mcp
    add session-mail hobby-session-mail-mcp
    add hwt          hobby-hwt-mcp
    echo ""
    CLAUDE_CONFIG_DIR="{{CONFIG_DIR}}" claude mcp list

# Build + install the hdash dashboard and htab, the Claude-mode overview pane
install-dash:
    cd tools/hdash && cargo install --path crates/hdash_app --locked
    cd tools/hdash && cargo install --path crates/htab --locked
    @echo "Installed hdash. If the retired dashboards are still on PATH:"
    @echo "    cargo uninstall hwt_app issues_app"

# A Bevy workspace's plugins, components and resources as linked HTML, from rustdoc JSON
install-atlas:
    cd tools/hatlas && cargo install --path . --locked

# The research CLI `/research` runs; the link removed is where the script it replaces was installed
install-hresearch:
    rm -f "{{BIN_DIR}}/hresearch"
    cd tools/hresearch && cargo install --path . --locked

# The research library: every project's cards in a zellij session of its own; needs the hlib layout (install-shell)
install-hlib:
    cd tools/hlib && cargo install --path .

# Repo maps in the terminal: diagrams, code links that open in hx, concepts Claude expands
install-hmap:
    cd tools/hmap && cargo install --path . --locked

# `lsps/` vendors four servers that used to be buildable only from the work checkout,
# which left a hobby-only machine unable to install them at all. They keep their
# original binary names on purpose: there is one Helix and one languages.toml across
# both accounts, so a second name would mean a second server running on every buffer.
# One binary, and `claude-skills-lsp` picks its account from CLAUDE_CONFIG_DIR at
# runtime. Building from here therefore REPLACES any build from the work checkout.
#
# `bevy_asset_lsp` is a separate hobby repo, so it is cloned rather than vendored.

# Build every language server this repo can: the vendored four, plus bevy_asset_lsp
install-lsps:
    #!/usr/bin/env bash
    set -euo pipefail
    for d in claude-lsp claude-skills-lsp treesitter-class-lsp path-lsp; do
        echo "  building $d"
        cargo install --path "{{REPO_ROOT}}/lsps/$d" --locked
    done
    src="{{FUN_REPOS}}/bevy_asset_lsp"
    if [ ! -d "$src/.git" ]; then
        mkdir -p "{{FUN_REPOS}}"
        echo "  cloning {{LSP_REMOTE}}"
        git clone "{{LSP_REMOTE}}" "$src"
    fi
    cargo install --path "$src"

# The parser CLI matters: `/hmml-extract` shells out to `hobby-mml-parser --lint`.

# Build + install the forked HMML language server and parser CLI
install-mml:
    cd lsps/hobby-mml-lsp && cargo install --path mml-lsp --locked
    cd lsps/hobby-mml-lsp && cargo install --path mml-parser --locked

# The parser CLI matters twice over: it is what `just structure` runs, and what a
# repo's own CI would call to gate on its structure.hstruct.

# Build + install the HSTRUCT language server and checker CLI
install-struct:
    cd lsps/hobby-struct-lsp && cargo install --path struct-lsp --locked
    cd lsps/hobby-struct-lsp && cargo install --path struct-parser --locked

# Build + install the .hresearch language server: goto-definition on a link opens it
install-research:
    cd lsps/hobby-research-lsp && cargo install --path . --locked

# A repo with no structure.hstruct is skipped in the sweep rather than reported:
# most have none yet, and listing them all would bury the ones that do.
#
# The walk goes four levels deep because a workspace gets one file per crate, at
# the crate root — `watershed/crates/watershed_editor/structure.hstruct`.

# Report every repo against the code quality standards it states
structure repo="":
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -n "{{repo}}" ]; then
        exec hobby-struct-parser "{{FUN_REPOS}}/{{repo}}"
    fi
    status=0
    while read -r spec; do
        dir=$(dirname "$spec")
        echo "── ${dir#{{FUN_REPOS}}/}"
        hobby-struct-parser "$dir" || status=1
    done < <(find "{{FUN_REPOS}}" -mindepth 2 -maxdepth 4 -name structure.hstruct \
                  -not -path '*/target/*' | sort)
    exit $status

# ---------------------------------------------------------------------------
# Diagnostics
# ---------------------------------------------------------------------------

# Report what is and isn't wired up on this machine
doctor:
    @cd "{{REPO_ROOT}}" && ./scripts/doctor.sh

# Run every test in the repo (all language servers + MCP servers + the dashboard + the hwt self-test)
test:
    cd lsps/hobby-mml-lsp && cargo test --workspace --locked
    cd lsps/hobby-struct-lsp && cargo test --workspace --locked
    cd lsps/hobby-research-lsp && cargo test --locked
    cd lsps/claude-lsp && cargo test --locked
    cd lsps/claude-skills-lsp && cargo test --locked
    cd lsps/treesitter-class-lsp && cargo test --locked
    cd lsps/path-lsp && cargo test --locked
    cd mcps/just-mcp && cargo test --locked
    cd mcps/lsp-mcp && cargo test --locked
    cd mcps/tree-extract && cargo test --locked
    cd mcps/session-mail && cargo test --locked
    cd mcps/hwt-mcp && cargo test --locked
    cd tools/hdash && cargo test --workspace --locked
    cd tools/hatlas && cargo test --locked
    cd tools/hlib && cargo test --locked
    cd tools/hmap && cargo test --locked
    bash scripts/test-aspect-state.sh
    bash scripts/test-hherd.sh

# ---------------------------------------------------------------------------
# Uninstall
# ---------------------------------------------------------------------------

# Leaves ~/.claude-hobby (and therefore the login) and both git repos untouched;
# delete those by hand if you really mean to.

# Remove the symlinks this repo installs
uninstall:
    #!/usr/bin/env bash
    set -euo pipefail
    rm -f "{{NU_DIR}}/hwt.nu" "{{NU_DIR}}/hcdev.nu" "{{ZJ_LAYOUTS}}/hobby-dev.kdl" "{{ZJ_LAYOUTS}}/hobby-claude.kdl" "{{ZJ_LAYOUTS}}/notes-task.kdl" "{{ZJ_LAYOUTS}}/hlib.kdl"
    rm -f "{{BIN_DIR}}/chobby" "{{BIN_DIR}}/hx-claude" "{{BIN_DIR}}/zj-notes" "{{BIN_DIR}}/zj-understanding" "{{BIN_DIR}}/hherd" "$HOME/.config/systemd/user/herdr-server.service"
    rm -f "$HOME/fun_worktrees/AGENTS.md"
    rm -f "{{CONFIG_DIR}}/settings.json" "{{CONFIG_DIR}}/CLAUDE.md"
    rm -f "{{CONFIG_DIR}}"/commands/*.md "{{CONFIG_DIR}}"/hooks/*.sh
    echo "Unlinked. Still present on purpose:"
    echo "  {{CONFIG_DIR}}          (holds your login — delete by hand to log out)"
    echo "  the `use` lines in config.nu   (remove by hand)"
