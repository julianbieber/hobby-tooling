#!/usr/bin/env bash
# Fixture test for hook.sh: renders a Claude transcript and a run of Vibe payloads, and
# asserts what the conversation file shows.
# Run: ./test.sh   (needs jaq)

set -euo pipefail

HOOK="$(cd "$(dirname "$0")" && pwd)/hook.sh"
TMP=$(mktemp -d)
SESSION="conversation-test-$$"
export ZELLIJ_SESSION_NAME=$SESSION ZELLIJ_PANE_ID=1
VIEW="/tmp/claude-conversation-$SESSION-p1.md"
LOG="/tmp/vibe-conversation-$SESSION.jsonl"
trap 'rm -rf "$TMP" "$VIEW" "$LOG"' EXIT
FAIL=0

check() {
  if [ "$2" = "$3" ]; then echo "ok   $1"; else
    echo "FAIL $1: expected '$3', got '$2'"
    FAIL=1
  fi
}
count() { grep -cF -- "$1" "$VIEW" || true; }
vibe() { jaq -nc --arg s "$SESSION" --argjson p "$1" '{session_id: $s, parent_session_id: null, transcript_path: "/nonexistent"} + $p' | "$HOOK"; }

cat >"$TMP/claude.jsonl" <<'EOT'
{"type":"user","message":{"role":"user","content":"claude prompt"}}
{"type":"assistant","message":{"content":[{"type":"text","text":"on it"},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"echo one"}}]}}
{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"one"}]}}
EOT
jaq -nc --arg t "$TMP/claude.jsonl" '{hook_event_name: "Stop", transcript_path: $t, last_assistant_message: "claude done"}' | "$HOOK"
check "a Claude turn is headed Claude" "$(count '## 🤖 Claude')" 1
check "a Claude tool result is shown" "$(grep -cx one "$VIEW")" 1
check "Claude's last message is folded in" "$(count 'claude done')" 1

vibe '{"hook_event_name":"pre_agent","prompt":"vibe prompt"}'
check "the prompt is shown before any reply" "$(count 'vibe prompt')" 1
check "a new conversation replaces the last one" "$(count 'claude done')" 0

vibe '{"hook_event_name":"post_llm","response_text":"both at once","tool_calls":[{"tool_name":"file_system.bash","tool_call_id":"c1","tool_input":{"command":"echo hi"}},{"tool_name":"file_system.bash","tool_call_id":"c2","tool_input":{"command":"false"}}]}'
check "text before a tool call is shown" "$(count 'both at once')" 1
check "a call is shown before its result" "$(count 'echo hi')" 1
vibe '{"hook_event_name":"post_tool","tool_name":"file_system.bash","tool_call_id":"c1","tool_status":"success","tool_output":{"returncode":0,"stdout":"from-c1\n","stderr":""}}' &
vibe '{"hook_event_name":"post_tool","tool_name":"file_system.bash","tool_call_id":"c2","tool_status":"success","tool_output":{"returncode":3,"stdout":"","stderr":"from-c2\n"}}' &
wait
check "calls ending together both show their result" "$(count 'from-c1')$(count 'from-c2')" 11
check "a non-zero exit code is shown" "$(count 'exit code 3')" 1

vibe '{"hook_event_name":"post_llm","response_text":"","tool_calls":[{"tool_name":"file_system.read_file","tool_call_id":"c3","tool_input":{"file_path":"/x"}}]}'
vibe '{"hook_event_name":"post_tool","tool_name":"file_system.read_file","tool_call_id":"c3","tool_status":"failure","tool_output":null,"tool_error":"no such file","tool_output_text":"no such file"}'
check "a failed call is marked as an error" "$(grep -A3 -F '_result (error):_' "$VIEW" | grep -c 'no such file')" 1

vibe '{"hook_event_name":"post_llm","response_text":"vibe done","tool_calls":[]}'
check "the final reply is shown" "$(count 'vibe done')" 1
check "one turn has one header" "$(count '## 🤖 Vibe')" 1

vibe '{"hook_event_name":"post_llm","response_text":"subagent text","tool_calls":[],"parent_session_id":"root"}'
check "a subagent leaves the view alone" "$(count 'subagent text')" 0
check "the log is private to the user" "$(stat -c %a "$LOG")" 600

exit $FAIL
