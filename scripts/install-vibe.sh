#!/usr/bin/env bash
# Make Mistral Vibe's home ($VIBE_HOME, default ~/.vibe) the hobby one: its
# just-mcp, lsp-mcp and tree-extract servers run the hobby-* binaries, and its
# hooks.toml is this repo's settings/vibe.hooks.toml, so the hobby hooks run under
# Vibe as they do under Claude.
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
for pair in just-mcp:hobby-just-mcp lsp-mcp:hobby-lsp-mcp tree-extract:hobby-tree-extract-mcp; do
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
if [s.unwrap() for s in current] == [s.unwrap() for s in kept] + added:
    sys.exit(0)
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
    echo "  $CONFIG: MCP servers already the hobby ones"
else
    backup="$CONFIG.pre-hobby-tooling.$(date +%Y%m%d%H%M%S)"
    cp -p "$CONFIG" "$backup"
    cat "$NEW" >"$CONFIG"
    echo "  $CONFIG: MCP servers set to the hobby ones (previous: $backup)"
fi
for s in "${servers[@]}"; do
    [ -n "${s#*=}" ] && echo "    ${s%%=*} -> ${s#*=}"
done

"$HERE/link-dotfile.sh" "$REPO/settings/vibe.hooks.toml" "$HOME_DIR/hooks.toml"
