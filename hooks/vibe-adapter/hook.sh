#!/usr/bin/env -S -u BASH_ENV bash
# Run a hobby Claude Code hook under Mistral Vibe: `vibe-adapter.sh <hook>` reads a
# Vibe hook payload on stdin, hands the named hook (`<hook>.sh` beside this script)
# the same event in Claude Code's shape, and prints the hook's answer in Vibe's
# shape. So every hook is written once, against Claude's payload, and runs under
# either agent.
#
# The hook sees HOBBY_AGENT=vibe. An event the hook has no Claude counterpart for
# runs nothing. Always exits 0: a tool the hook blocked, by a `block` decision or by
# exit 2, comes back as a Vibe `deny` with the hook's reason.

set -uo pipefail

INPUT=$(cat)
NAME=${1:-}
[[ "$NAME" =~ ^[a-z0-9-]+$ ]] || exit 0
HOOK="$(dirname "$0")/$NAME.sh"
[ -x "$HOOK" ] || exit 0

CLAUDE_INPUT=$(printf '%s' "$INPUT" | jaq -c '
  def tool: (split(".") | last) as $leaf
    | {bash: "Bash", read_file: "Read", write_file: "Write", edit: "Edit", grep: "Grep"}[$leaf] // $leaf;
  {session_start: "SessionStart", pre_agent: "UserPromptSubmit", pre_tool: "PreToolUse",
   post_tool: "PostToolUse", post_agent: "Stop", notification: "Notification",
   session_end: "SessionEnd"}[.hook_event_name] as $event
  | select($event != null)
  | . + {hook_event_name: $event}
  | if .tool_name then .tool_name |= tool else . end
  | if .notification_type then .notification_type |= (
      {approval_requested: "permission_prompt", question_asked: "elicitation_dialog",
       turn_failed: "idle_prompt"}[.] // .) else . end
  | if $event == "PostToolUse" then
      .tool_response = {
        stdout: (.tool_output.stdout? // .tool_output_text // ""),
        stderr: (.tool_output.stderr? // ""),
        exit_code: (.tool_output.returncode? // (if .tool_status == "success" then 0 else 1 end))
      } | del(.tool_output)
    else . end
' 2>/dev/null) || exit 0
[ -n "$CLAUDE_INPUT" ] || exit 0

ERR=$(mktemp) || exit 0
trap 'rm -f "$ERR"' EXIT
OUT=$(printf '%s' "$CLAUDE_INPUT" | HOBBY_AGENT=vibe "$HOOK" 2>"$ERR")
CODE=$?

if [ "$CODE" = 2 ]; then
  jaq -nc --arg r "$(cat "$ERR")" '{decision: "deny", reason: $r}'
  exit 0
fi
[ -n "$OUT" ] || exit 0
printf '%s' "$OUT" | jaq -c '
  (if .decision == "block" or .decision == "deny" then {decision: "deny", reason: .reason} else {} end)
  + (if .hookSpecificOutput.additionalContext then
       {hook_specific_output: {additional_context: .hookSpecificOutput.additionalContext}} else {} end)
  + (if .systemMessage then {system_message: .systemMessage} else {} end)
' 2>/dev/null || true
exit 0
