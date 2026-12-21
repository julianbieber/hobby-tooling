#!/usr/bin/env bash
# PostToolUse hook: records a PR the agent opens with `gh pr create`.
#
# From a task worktree (~/fun_worktrees/PROJECT/TOPIC/TASK) the PR is appended to
# the task's notes `prs.json`. From an aspect worktree
# (~/fun_aspects/PROJECT/TOPIC/TASK/NAME) it becomes `pr` in that aspect's
# `aspect.json`, an `open` or `active` aspect moves to `pr`, and every task in
# the aspect's `blocks` is set to wait on the PR.
#
# Input: JSON on stdin from Claude Code PostToolUse, with
#        { tool_name, tool_input, tool_output, cwd }.
# Effect only — never blocks, always exits 0. Does not commit the notes repo.

set -uo pipefail

INPUT=$(cat)

# Only Bash tool calls.
TOOL=$(echo "$INPUT" | jaq -r '.tool_name // empty')
[ "$TOOL" = "Bash" ] || exit 0

# Only `gh pr create` invocations.
CMD=$(echo "$INPUT" | jaq -r '.tool_input.command // empty')
echo "$CMD" | grep -Eq 'gh[[:space:]]+pr[[:space:]]+create' || exit 0

# Only on success. The exit-code field location has varied across Claude Code versions.
EXIT=$(echo "$INPUT" | jaq -r '.tool_output.exit_code // .tool_response.exit_code // 0')
[ "$EXIT" = "0" ] || exit 0

# Grab the command's stdout (field name has varied; try the known variants).
OUT=$(echo "$INPUT" | jaq -r '.tool_output.stdout // .tool_response.stdout // .tool_response // empty')

# Extract the PR URL `gh pr create` prints.
URL=$(echo "$OUT" | grep -Eo 'https://github\.com/[^[:space:]]+/pull/[0-9]+' | head -n1 || true)
[ -n "$URL" ] || exit 0
TITLE=$(gh pr view "$URL" --json title -q '.title' 2>/dev/null) || exit 0

CWD=$(echo "$INPUT" | jaq -r '.cwd // empty')
NOTES_BASE="$HOME/fun_repos/hobby-mimisbrunnr/notes"

record_aspect_pr() {
  local rel=${CWD#"$HOME/fun_aspects"/} project topic task name meta tmp blocked
  IFS=/ read -r project topic task name _ <<<"$rel"
  meta="$NOTES_BASE/$project/$topic/$task/aspects/$name/aspect.json"
  [ -f "$meta" ] || return 0
  tmp=$(mktemp)
  if jaq --arg url "$URL" \
    '.pr = $url | (.state // "open") as $s | if $s == "open" or $s == "active" then .state = "pr" else . end' \
    "$meta" > "$tmp" 2>/dev/null; then
    mv "$tmp" "$meta"
  else
    rm -f "$tmp"
    return 0
  fi
  jaq -r '.blocks // [] | .[]' "$meta" 2>/dev/null | while IFS=/ read -r blocked_project blocked; do
    [ -n "$blocked_project" ] && [ -n "$blocked" ] || continue
    HWT_URL="$URL" HWT_TASK="$blocked" HWT_PROJECT="$blocked_project" \
      nu -n -c 'use ~/.config/nushell/hwt.nu *; hwt block --pr $env.HWT_URL --task $env.HWT_TASK --project $env.HWT_PROJECT' \
      >/dev/null 2>&1 || true
  done
}

case "$CWD" in
  "$HOME/fun_aspects"/*/*/*/*)
    record_aspect_pr
    exit 0
    ;;
esac

WORKTREE_BASE="$HOME/fun_worktrees"
case "$CWD" in
  "$WORKTREE_BASE"/*/*/*) : ;;
  *) exit 0 ;;
esac
REL=${CWD#"$WORKTREE_BASE"/}
PROJECT=${REL%%/*}
REST=${REL#*/}
TOPIC=${REST%%/*}
REST=${REST#*/}
TASK=${REST%%/*}
[ -n "$PROJECT" ] && [ -n "$TOPIC" ] && [ -n "$TASK" ] || exit 0

# owner/repo is the base repo in the URL itself (more reliable than gh fields).
REPO=$(echo "$URL" | sed -nE 's#https://github\.com/([^/]+/[^/]+)/pull/[0-9]+#\1#p')
OPENED=$(date '+%Y-%m-%d')

NOTES_DIR="$NOTES_BASE/$PROJECT/$TOPIC/$TASK"
PRS="$NOTES_DIR/prs.json"
mkdir -p "$NOTES_DIR"
[ -s "$PRS" ] || echo '[]' > "$PRS"

# Skip if this URL is already recorded.
if jaq -e --arg u "$URL" 'any(.[]?; .url == $u)' "$PRS" >/dev/null 2>&1; then
  exit 0
fi

# Append the entry (omit repo/title when empty).
TMP=$(mktemp)
if jaq --arg url "$URL" --arg repo "$REPO" --arg title "$TITLE" --arg opened "$OPENED" \
  '. + [ ({url: $url}
          + (if $repo  != "" then {repo: $repo}   else {} end)
          + (if $title != "" then {title: $title} else {} end)
          + {opened: $opened}) ]' \
  "$PRS" > "$TMP" 2>/dev/null; then
  mv "$TMP" "$PRS"
else
  rm -f "$TMP"
fi

exit 0
