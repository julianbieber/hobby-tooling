#!/usr/bin/env bash
# Report what is and isn't wired up, and what to run to fix each gap.
#
# Usage: doctor.sh

set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CFG="$HOME/.claude-hobby"
NU="${XDG_CONFIG_HOME:-$HOME/.config}/nushell"
NOTES="$HOME/fun_repos/hobby-mimisbrunnr"

gaps=0

ok()   { printf '  \033[32m✓\033[0m %s\n' "$1"; }
bad()  { printf '  \033[31m✗\033[0m %-46s \033[2m%s\033[0m\n' "$1" "$2"; gaps=$((gaps + 1)); }
warn() { printf '  \033[33m-\033[0m %-46s \033[2m%s\033[0m\n' "$1" "$2"; }

echo "Account isolation"
[ -d "$CFG" ] && ok "config dir $CFG" || bad "config dir missing" "just bootstrap-config"
[ -e "$CFG/settings.json" ] && ok "settings.json linked" || bad "settings.json not linked" "just bootstrap-config"
[ -e "$CFG/CLAUDE.md" ] && ok "account CLAUDE.md linked" || bad "account CLAUDE.md not linked" "just bootstrap-config"
if [ -e "$HOME/fun_worktrees/AGENTS.md" ]; then ok "worktree AGENTS.md linked"; else bad "worktree AGENTS.md not linked" "just install-claude-md"; fi
if [ -f "$CFG/.credentials.json" ]; then
    ok "logged in to the private account"
else
    bad "not logged in" "chobby   then  /login"
fi
if command -v chobby >/dev/null 2>&1; then ok "chobby on PATH"; else bad "chobby not on PATH" "just install-chobby"; fi
if command -v hresearch >/dev/null 2>&1; then ok "hresearch on PATH"; else warn "hresearch not on PATH (/research needs it)" "just install-hresearch"; fi

echo ""
echo "Skills and hooks"
want_sk=0
unlinked_sk=()
while IFS= read -r src; do
    want_sk=$((want_sk + 1))
    rel=${src%/skill.md}; rel=${rel##*/skills/}
    link="$CFG/commands/$rel.md"
    if [ ! -h "$link" ] || [ "$(readlink -f "$link")" != "$(readlink -f "$src")" ]; then
        unlinked_sk+=("/$rel")
    fi
done < <(find "$HERE/../skills" -mindepth 2 -maxdepth 2 -name skill.md 2>/dev/null)
if [ "${#unlinked_sk[@]}" -eq 0 ]; then
    ok "$want_sk skills linked"
else
    bad "$((want_sk - ${#unlinked_sk[@]}))/$want_sk skills linked" "just install-skills — ${unlinked_sk[*]}"
fi
n_stale_sk=$(find "$CFG/commands" -mindepth 1 -maxdepth 2 -xtype l 2>/dev/null | wc -l)
[ "$n_stale_sk" -eq 0 ] || bad "$n_stale_sk skill links point at nothing" "just install-skills"
n_hk=$(ls "$CFG"/hooks/*.sh 2>/dev/null | grep -vc '/herdr-agent-state\.sh$')
want_hk=$(find "$HERE/../hooks" -mindepth 2 -maxdepth 2 -name hook.sh 2>/dev/null | wc -l)
[ "$n_hk" -eq "$want_hk" ] && ok "$want_hk hooks installed" || bad "$n_hk/$want_hk hooks installed" "just install-hooks"
# Named separately from the count because settings.json registers this one on
# PostToolUse with an empty matcher: unlinked, it fails after EVERY tool call, and
# a bare count would report the gap as "5/6" without saying which hook is loud.
if [ -e "$CFG/hooks/claude-conversation.sh" ]; then
    ok "conversation dump hook linked"
else
    bad "conversation dump hook missing" "just install-hooks"
fi
if [ -e "$CFG/hooks/session-state.sh" ] && grep -q 'hooks/session-state.sh' "$CFG/settings.json" 2>/dev/null; then
    ok "session-state hook linked and registered (hdash busy/idle badges)"
else
    bad "session-state hook not linked or not in settings.json" "just install-hooks bootstrap-config"
fi
if command -v hx-claude >/dev/null 2>&1; then
    if [ "$(readlink -f "$(command -v hx-claude)")" = "$(readlink -f "$HERE/../bin/hx-claude")" ]; then
        ok "hx-claude on PATH, from this checkout"
    else
        warn "hx-claude resolves outside this checkout" "just install-conversation"
    fi
else
    bad "hx-claude not on PATH" "just install-conversation"
fi
# ctrl-g opens $EDITOR, so a dump nothing points at is still an invisible failure.
# A warn, not a gap: the shell profile is outside this repo's control.
if [ "${EDITOR:-}" = "hx-claude" ]; then
    ok "EDITOR=hx-claude (ctrl-g shows the conversation)"
else
    warn "EDITOR is ${EDITOR:-<unset>}, not hx-claude" "set it in ~/.config/nushell/env.nu"
fi

echo ""
echo "Shell"
[ -h "$NU/hwt.nu" ]   && ok "hwt.nu linked"   || bad "hwt.nu not linked"   "just install-shell"
[ -h "$NU/hcdev.nu" ] && ok "hcdev.nu linked" || bad "hcdev.nu not linked" "just install-shell"
if grep -qE '^[[:space:]]*use[[:space:]]+hwt\.nu' "$NU/config.nu" 2>/dev/null; then
    ok "config.nu loads the hobby modules"
else
    bad "config.nu does not load them" "just wire-nushell"
fi
# -h before -e, deliberately. `-e` alone is true for a regular file some *other*
# repo installed, which is how ~/.config/zellij/config.kdl went unnoticed: present,
# working, and owned by the home dotfiles repo. A real file here is a gap, not a pass.
ZJ="${XDG_CONFIG_HOME:-$HOME/.config}/zellij"
for f in "config.kdl" "layouts/hobby-dev.kdl" "layouts/hobby-claude.kdl"; do
    name=$(basename "$f")
    if [ -h "$ZJ/$f" ]; then
        ok "$name linked"
    elif [ -e "$ZJ/$f" ]; then
        bad "$name is a real file, not a link" "just install-shell"
    else
        bad "$name not linked" "just install-shell"
    fi
done
for pair in "bin/zj-notes:$HOME/.local/bin/zj-notes" \
            "bin/zj-understanding:$HOME/.local/bin/zj-understanding" \
            "dotfiles/zellij/layouts/notes-task.kdl:$ZJ/layouts/notes-task.kdl" \
            "dotfiles/zellij/layouts/hlib.kdl:$ZJ/layouts/hlib.kdl"; do
    src="$HERE/../${pair%%:*}"
    dst="${pair#*:}"
    name=$(basename "$dst")
    if [ -h "$dst" ] && [ "$(readlink -f "$dst")" = "$(readlink -f "$src")" ]; then
        ok "$name linked, from this checkout"
    elif [ -e "$dst" ] || [ -h "$dst" ]; then
        bad "$name resolves outside this checkout" "just install-shell"
    else
        bad "$name not linked" "just install-shell"
    fi
done

if command -v leftwm >/dev/null 2>&1; then
    if [ "$(readlink -f "${XDG_CONFIG_HOME:-$HOME/.config}/leftwm/themes/current")" = "$(readlink -f "$HERE/../dotfiles/leftwm/forest")" ]; then
        ok "leftwm theme linked, from this checkout"
    else
        warn "leftwm theme resolves outside this checkout" "just install-theme"
    fi
fi

echo ""
echo "Repos"
[ -d "$NOTES/.git" ] && ok "notes repo at $NOTES" || bad "notes repo missing" "just clone-notes"
# Resolve the main checkout: from inside a worktree, git-common-dir points at the
# main repo's .git, so its parent is the checkout whose identity actually matters.
if common=$(git rev-parse --git-common-dir 2>/dev/null); then
    case "$common" in /*) ;; *) common="$PWD/$common" ;; esac
    MAIN_CHECKOUT=$(cd "$(dirname "$common")" && pwd)
else
    MAIN_CHECKOUT=$PWD
fi
# Every repo, because the global identity is the work one and a repo that never
# overrode it commits as work — the silent case, which looks fine until the commits
# are already pushed. `git config user.email` reports the *resolved* value, so a
# repo covered only by the includeIf passes without needing local config.
wrong=0
for r in "$MAIN_CHECKOUT" "$NOTES" "$HOME/fun_repos"/*/; do
    [ -e "$r/.git" ] || continue
    e=$(git -C "$r" config user.email 2>/dev/null || true)
    [ "$e" = "julian.bieber.1992@gmail.com" ] || wrong=$((wrong + 1))
done
if [ "$wrong" -eq 0 ]; then
    ok "every repo under ~/fun_repos commits as julian.bieber.1992@gmail.com"
else
    bad "$wrong repo(s) commit as someone else" "just git-identity"
fi
[ -d "$HOME/fun_worktrees" ] && ok "~/fun_worktrees exists" || bad "~/fun_worktrees missing" "just clone-notes"

echo ""
echo "Optional extras"
if command -v hdash >/dev/null 2>&1; then ok "hdash built"; else warn "hdash not built" "just install-dash"; fi
if command -v htab >/dev/null 2>&1; then ok "htab built"; else warn "htab not built (the Claude-mode overview pane)" "just install-dash"; fi
if command -v hatlas >/dev/null 2>&1; then ok "hatlas built"; else warn "hatlas not built" "just install-atlas"; fi
if command -v hlib >/dev/null 2>&1; then ok "hlib built"; else warn "hlib not built (the research library)" "just install-hlib"; fi
if command -v hmap >/dev/null 2>&1; then ok "hmap built"; else warn "hmap not built (the repo map viewer)" "just install-hmap"; fi
# The two dashboards hdash replaces. Reported so a machine that installed them before the
# merge is told to reclaim the names, rather than silently keeping two stale binaries.
for b in hwt-overview hgh-issues; do
    if command -v "$b" >/dev/null 2>&1; then
        warn "$b is retired but still on PATH" "cargo uninstall hwt_app issues_app"
    fi
done
for b in hobby-mml-lsp hobby-mml-parser; do
    if command -v "$b" >/dev/null 2>&1; then ok "$b built"; else warn "$b not built" "just install-mml"; fi
done

for b in hobby-struct-lsp hobby-struct-parser; do
    if command -v "$b" >/dev/null 2>&1; then ok "$b built"; else warn "$b not built" "just install-struct"; fi
done
if command -v hobby-research-lsp >/dev/null 2>&1; then ok "hobby-research-lsp built"; else warn "hobby-research-lsp not built" "just install-research"; fi
echo ""
echo "Helix"
if command -v hx >/dev/null 2>&1; then
    ok "hx on PATH"
else
    warn "hx not on PATH" "just install, in the Helix checkout"
fi
echo ""
echo "MCP servers"
mcp_list=$(CLAUDE_CONFIG_DIR="$CFG" claude mcp list 2>/dev/null || true)
n_mcp=$(grep -c 'Connected' <<<"$mcp_list" || true)
[ "${n_mcp:-0}" -gt 0 ] && ok "$n_mcp connected" || warn "none connected" "just install-mcps"
if grep -q '^hwt:.*Connected' <<<"$mcp_list"; then ok "hwt connected (tasks, aspects, sessions)"; else bad "hwt MCP server not connected (the stage skills call nothing else)" "just install-mcps"; fi
if command -v hmail >/dev/null 2>&1; then ok "hmail on PATH (session mail)"; else bad "hmail not on PATH (the stage skills wait and message through it)" "just install-mcps"; fi

echo ""
echo "Vibe"
VIBE_DIR="${VIBE_HOME:-$HOME/.vibe}"
if ! command -v vibe >/dev/null 2>&1; then
    warn "vibe not on PATH (the second agent)" "pipx install mistral-vibe, then just install-vibe"
else
    ok "vibe on PATH"
    if [ -h "$VIBE_DIR/hooks.toml" ] && [ "$(readlink -f "$VIBE_DIR/hooks.toml")" = "$(readlink -f "$HERE/../settings/vibe.hooks.toml")" ]; then
        ok "hooks.toml linked"
    else
        bad "$VIBE_DIR/hooks.toml is not this repo's" "just install-vibe"
    fi
    if [ -h "$VIBE_DIR/AGENTS.md" ] && [ "$(readlink -f "$VIBE_DIR/AGENTS.md")" = "$(readlink -f "$HERE/../dotfiles/claude-md/hobby.CLAUDE.md")" ]; then
        ok "global hobby rules linked"
    else
        bad "$VIBE_DIR/AGENTS.md is not the hobby rules" "just install-vibe"
    fi
    vtrust_missing=()
    for t in "$HOME/fun_worktrees" "$HOME/fun_aspects" "$HOME/fun_repos"; do
        sed -n '/^trusted/,/\]/p' "$VIBE_DIR/trusted_folders.toml" 2>/dev/null | grep -qF "\"$(readlink -m "$t")\"" || vtrust_missing+=("$t")
    done
    [ "${#vtrust_missing[@]}" -eq 0 ] && ok "hobby trees trusted" || bad "not trusted: ${vtrust_missing[*]}" "just install-vibe"
    n_vmcp=$(grep -cE '^command = ".*/hobby-(just|lsp|tree-extract|session-mail|hwt)-mcp"' "$VIBE_DIR/config.toml" 2>/dev/null || true)
    [ "${n_vmcp:-0}" -eq 5 ] && ok "hobby MCP servers in config.toml" || bad "${n_vmcp:-0}/5 hobby MCP servers in config.toml" "just install-mcps install-vibe"
    vsk_missing=() vsk_foreign=()
    for src in "$HERE"/../skills/*/skill.md; do
        n=$(basename "$(dirname "$src")")
        [ "$(readlink -f "$VIBE_DIR/skills/$n/SKILL.md")" = "$(readlink -f "$src")" ] || vsk_missing+=("$n")
    done
    for d in "$VIBE_DIR"/skills/*; do
        [ -e "$d" ] || [ -h "$d" ] || continue
        [ -f "$HERE/../skills/$(basename "$d")/skill.md" ] || vsk_foreign+=("$(basename "$d")")
    done
    if [ "${#vsk_missing[@]}" -eq 0 ] && [ "${#vsk_foreign[@]}" -eq 0 ]; then
        ok "skills are this repo's, and only those"
    else
        bad "skills: not linked: ${vsk_missing[*]:-none}; not ours: ${vsk_foreign[*]:-none}" "just install-skills"
    fi
fi

echo ""
if [ "$gaps" -eq 0 ]; then
    printf '\033[32mNo gaps.\033[0m Optional items marked - are yours to opt into.\n'
else
    printf '\033[31m%d gap(s).\033[0m Run the commands shown, or `just bootstrap` for all of them.\n' "$gaps"
fi
