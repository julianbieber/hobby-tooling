#!/usr/bin/env bash
# Fixture test for hook.sh: feeds Vibe payloads through the adapter to a probe hook and
# asserts what the probe received and what the adapter printed back.
# Run: ./test.sh   (needs jaq)

set -euo pipefail

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
cp "$(cd "$(dirname "$0")" && pwd)/hook.sh" "$TMP/vibe-adapter.sh"
cat >"$TMP/probe.sh" <<'EOF'
#!/usr/bin/env bash
cat >"$(dirname "$0")/seen.json"
printf '%s' "$HOBBY_AGENT" >"$(dirname "$0")/agent"
case "$(jaq -r .hook_event_name "$(dirname "$0")/seen.json")" in
  SessionStart) printf '{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"ctx"}}' ;;
  PreToolUse) [ -f "$(dirname "$0")/block" ] && printf '{"decision":"block","reason":"no"}' ;;
  Stop) [ -f "$(dirname "$0")/exit2" ] && { echo "refused" >&2; exit 2; } ;;
esac
exit 0
EOF
chmod +x "$TMP/vibe-adapter.sh" "$TMP/probe.sh"
FAIL=0
BASE='{"session_id":"s-1","transcript_path":"/t","cwd":"/tmp/x","parent_session_id":null}'

send() { jaq -c ". + $1" <<<"$BASE" | "$TMP/vibe-adapter.sh" "${2:-probe}"; }
seen() { jaq -r "$1" "$TMP/seen.json"; }
check() {
  if [ "$2" = "$3" ]; then echo "ok   $1"; else
    echo "FAIL $1: expected '$3', got '$2'"
    FAIL=1
  fi
}

OUT=$(send '{"hook_event_name":"session_start","source":"startup"}')
check "session_start is SessionStart" "$(seen .hook_event_name)" SessionStart
check "source passes through" "$(seen .source)" startup
check "hook sees HOBBY_AGENT=vibe" "$(cat "$TMP/agent")" vibe
check "context comes back in Vibe's shape" "$(jaq -r .hook_specific_output.additional_context <<<"$OUT")" ctx

send '{"hook_event_name":"pre_agent","prompt":"hi"}' >/dev/null
check "pre_agent is UserPromptSubmit" "$(seen .hook_event_name)" UserPromptSubmit
check "prompt passes through" "$(seen .prompt)" hi

OUT=$(send '{"hook_event_name":"pre_tool","tool_name":"file_system.bash","tool_input":{"command":"ls"}}')
check "pre_tool is PreToolUse" "$(seen .hook_event_name)" PreToolUse
check "file_system.bash is Bash" "$(seen .tool_name)" Bash
check "tool_input passes through" "$(seen .tool_input.command)" ls
check "no answer prints nothing" "$OUT" ""
touch "$TMP/block"
OUT=$(send '{"hook_event_name":"pre_tool","tool_name":"file_system.bash","tool_input":{"command":"ls"}}')
check "block becomes deny" "$(jaq -r .decision <<<"$OUT")" deny
check "block keeps its reason" "$(jaq -r .reason <<<"$OUT")" no

send '{"hook_event_name":"pre_tool","tool_name":"file_system.read_file","tool_input":{"file_path":"/a"}}' >/dev/null
check "read_file is Read" "$(seen .tool_name)" Read
send '{"hook_event_name":"pre_tool","tool_name":"web.fetch","tool_input":{}}' >/dev/null
check "an unmapped tool keeps its leaf" "$(seen .tool_name)" fetch

send '{"hook_event_name":"post_tool","tool_name":"file_system.bash","tool_input":{"command":"gh pr create"},"tool_status":"success","tool_output":{"returncode":0,"stdout":"https://x/pull/1\n","stderr":""},"tool_output_text":"..."}' >/dev/null
check "post_tool is PostToolUse" "$(seen .hook_event_name)" PostToolUse
check "stdout reaches tool_response" "$(seen .tool_response.stdout)" "https://x/pull/1"
check "returncode is exit_code" "$(seen .tool_response.exit_code)" 0
check "tool_output is dropped" "$(seen .tool_output)" null
send '{"hook_event_name":"post_tool","tool_name":"file_system.edit","tool_status":"failure","tool_output":null,"tool_output_text":"boom"}' >/dev/null
check "a failed tool exits 1" "$(seen .tool_response.exit_code)" 1
check "a failed tool's text is its stdout" "$(seen .tool_response.stdout)" boom

send '{"hook_event_name":"notification","notification_type":"approval_requested"}' >/dev/null
check "approval_requested is permission_prompt" "$(seen .notification_type)" permission_prompt
send '{"hook_event_name":"notification","notification_type":"turn_completed"}' >/dev/null
check "an unmapped notification passes through" "$(seen .notification_type)" turn_completed

touch "$TMP/exit2"
OUT=$(send '{"hook_event_name":"post_agent","response_text":"done"}')
check "post_agent is Stop" "$(seen .hook_event_name)" Stop
check "exit 2 becomes deny with stderr" "$(jaq -r .reason <<<"$OUT")" refused

send '{"hook_event_name":"session_end","reason":"exit"}' >/dev/null
check "session_end is SessionEnd" "$(seen .hook_event_name)" SessionEnd

rm "$TMP/seen.json"
send '{"hook_event_name":"pre_llm"}' >/dev/null
check "an event with no Claude counterpart runs nothing" "$([ -f "$TMP/seen.json" ] && echo ran || echo skipped)" skipped
OUT=$(send '{"hook_event_name":"session_start"}' "../probe")
check "a hook name outside the dir is refused" "$OUT" ""
OUT=$(send '{"hook_event_name":"session_start"}' missing)
check "a missing hook runs nothing" "$OUT" ""

exit $FAIL
