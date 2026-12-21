#!/usr/bin/env bash
# Make $VIBE_HOME/skills (default ~/.vibe/skills) hold this repo's skills and nothing else:
# each is a directory whose SKILL.md links to the skill.md Claude reads.
#
# Anything else found there is taken out. A link is deleted; a real file or directory is
# moved to $VIBE_HOME/skills.pre-hobby-tooling.<timestamp>/, and the path printed.
#
# Usage: link-vibe-skills.sh

set -euo pipefail

REPO="$(dirname "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)")"
HOME_DIR="${VIBE_HOME:-$HOME/.vibe}"
SKILLS="$HOME_DIR/skills"
ASIDE="$SKILLS.pre-hobby-tooling.$(date +%Y%m%d%H%M%S)"

links_only() {
    [ -d "$1" ] && [ -z "$(find "$1" -mindepth 1 ! -type l -print -quit)" ]
}

mkdir -p "$SKILLS"
while IFS= read -r -d '' entry; do
    name=$(basename "$entry")
    if [ -h "$entry" ]; then
        rm "$entry"
        echo "  removed from Vibe: link $name"
    elif links_only "$entry"; then
        [ -f "$REPO/skills/$name/skill.md" ] && continue
        rm -r "$entry"
        echo "  removed from Vibe: $name"
    else
        mkdir -p "$ASIDE"
        mv "$entry" "$ASIDE/"
        echo "  moved aside: $name -> $ASIDE/$name"
    fi
done < <(find "$SKILLS" -mindepth 1 -maxdepth 1 -print0)

n=0
for src in "$REPO"/skills/*/skill.md; do
    dir="$SKILLS/$(basename "$(dirname "$src")")"
    mkdir -p "$dir"
    find "$dir" -mindepth 1 ! -name SKILL.md -delete
    ln -sfn "$src" "$dir/SKILL.md"
    n=$((n + 1))
done
echo "  $n skills linked into $SKILLS"
