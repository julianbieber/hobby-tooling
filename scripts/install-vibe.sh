#!/usr/bin/env bash
# Make Mistral Vibe's home ($VIBE_HOME, default ~/.vibe) the hobby one: its
# just-mcp, lsp-mcp, tree-extract, session-mail and hwt servers run the hobby-* binaries, and its
# hooks.toml is this repo's settings/vibe.hooks.toml, so the hobby hooks run under
# Vibe as they do under Claude. Vibe's signature on commits is turned off.
#
# Its AGENTS.md is the global hobby rules Claude reads as ~/.claude-hobby/CLAUDE.md,
# and ~/fun_worktrees, ~/fun_aspects and ~/fun_repos are trusted: Vibe ignores a
# project's AGENTS.md, and stops at a prompt, in a folder it does not trust.
#
# config.toml is edited in place with Vibe's own tomlkit, which keeps every other
# setting and comment. It is copied to config.toml.pre-hobby-tooling.<timestamp>
# first, and the path printed. Re-running changes nothing once it is right.
#
# Usage: install-vibe.sh

set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(dirname "$HERE")"
HOME_DIR="${VIBE_HOME:-$HOME/.vibe}"
CONFIG="$HOME_DIR/config.toml"

VIBE=$(command -v vibe) || { echo "  vibe is not on PATH — install it first (pipx install mistral-vibe)"; exit 1; }
PY=$(head -n1 "$(readlink -f "$VIBE")" | sed -n 's/^#! *//p')
"$PY" -c 'import tomlkit' 2>/dev/null || { echo "  cannot find Vibe's python with tomlkit (from $VIBE)"; exit 1; }

mkdir -p "$HOME_DIR"
[ -f "$CONFIG" ] || : >"$CONFIG"

servers=()
for pair in just-mcp:hobby-just-mcp lsp-mcp:hobby-lsp-mcp tree-extract:hobby-tree-extract-mcp session-mail:hobby-session-mail-mcp hwt:hobby-hwt-mcp; do
    name=${pair%%:*} bin=${pair#*:}
    if path=$(command -v "$bin"); then
        servers+=("$name=$path")
    else
        servers+=("$name=")
        echo "  $bin not on PATH — $name left out (just install-mcps)"
    fi
done

NEW=$(mktemp)
trap 'rm -f "$NEW"' EXIT
"$PY" -I - "$CONFIG" "$NEW" "${servers[@]}" <<'EOF'
import os
import sys
import tomlkit

src, dst, *pairs = sys.argv[1:]
with open(src) as f:
    doc = tomlkit.parse(f.read())
wanted = dict(p.split("=", 1) for p in pairs)
current = list(doc.get("mcp_servers", []))
kept = [s for s in current if s.get("name") not in wanted]
added = [
    {"name": name, "transport": "stdio", "command": command, "disabled_tools": []}
    for name, command in wanted.items()
    if command
]
runtime = os.environ.get("XDG_RUNTIME_DIR")
for entry in added:
    if entry["name"] == "session-mail" and runtime:
        entry["env"] = {"XDG_RUNTIME_DIR": runtime}
unsigned = doc.get("include_commit_signature") is False
if unsigned and [s.unwrap() for s in current] == [s.unwrap() for s in kept] + added:
    sys.exit(0)
if not unsigned:
    doc["include_commit_signature"] = False
servers = tomlkit.aot()
for s in kept:
    servers.append(s)
for entry in added:
    t = tomlkit.table()
    t.update(entry)
    servers.append(t)
doc["mcp_servers"] = servers
with open(dst, "w") as f:
    f.write(tomlkit.dumps(doc))
EOF

if [ ! -s "$NEW" ]; then
    echo "  $CONFIG: already the hobby settings"
else
    backup="$CONFIG.pre-hobby-tooling.$(date +%Y%m%d%H%M%S)"
    cp -p "$CONFIG" "$backup"
    cat "$NEW" >"$CONFIG"
    echo "  $CONFIG: set to the hobby MCP servers and unsigned commits (previous: $backup)"
fi
for s in "${servers[@]}"; do
    [ -n "${s#*=}" ] && echo "    ${s%%=*} -> ${s#*=}"
done

"$HERE/link-dotfile.sh" "$REPO/settings/vibe.hooks.toml" "$HOME_DIR/hooks.toml"
"$HERE/link-dotfile.sh" "$REPO/dotfiles/claude-md/hobby.CLAUDE.md" "$HOME_DIR/AGENTS.md"

"$PY" -I - "$HOME_DIR/trusted_folders.toml" "$HOME/fun_worktrees" "$HOME/fun_aspects" "$HOME/fun_repos" <<'EOF'
import os
import sys
import tomlkit

path, *trees = sys.argv[1:]
trees = [os.path.realpath(t) for t in trees]
doc = tomlkit.document()
if os.path.exists(path):
    with open(path) as f:
        doc = tomlkit.parse(f.read())
trusted = list(doc.get("trusted", []))
untrusted = list(doc.get("untrusted", []))
missing = [t for t in trees if t not in trusted]
if missing or any(t in untrusted for t in trees):
    doc["trusted"] = tomlkit.item(trusted + missing).multiline(True)
    doc["untrusted"] = [u for u in untrusted if u not in trees]
    new = path + ".new"
    with open(new, "w") as f:
        f.write(tomlkit.dumps(doc))
    os.replace(new, path)
for t in trees:
    print(f"  trusted {t}")
EOF
