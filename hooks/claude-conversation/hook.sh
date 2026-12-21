#!/bin/bash
# Rebuilds a readable, per-zellij-pane Markdown view of the pane's current agent
# conversation. Receives the hook JSON on stdin: Claude Code's Stop and PostToolUse,
# or Mistral Vibe's own pre_agent, post_llm and post_tool, without vibe-adapter.
#
# A Claude conversation is read from its transcript. A Vibe one is collected from the
# payloads in /tmp/vibe-conversation-<session id>.jsonl, so it starts at the first
# event the hook saw. A Vibe subagent leaves the view as it is.
#
# The companion `bin/hx-claude` is the $EDITOR wrapper ctrl-g opens, and puts this
# file in a vsplit beside the prompt buffer. Both derive the file path
# identically; that derivation is the contract between them, so a change here
# needs the same change there.

input=$(cat)
transcript=$(echo "$input" | jaq -r '.transcript_path // empty' 2>/dev/null)
event=$(echo "$input" | jaq -r '.hook_event_name // empty' 2>/dev/null)
# At Stop, the final assistant text is often not yet flushed to the transcript,
# so the conversation would lag by one message. The Stop payload carries it in
# last_assistant_message; fold it back in below.
last_msg=$(echo "$input" | jaq -r '.last_assistant_message // empty' 2>/dev/null)

# Pane-scoped key: the zellij session plus the pane id, so ctrl-g in one pane opens
# that pane's conversation even when several Claude panes (a task's tab and its
# aspects' tabs) share one session; a per-directory hash outside zellij.
#
# hcdev names its sessions `hcdev-<project>-<topic>-<task>`, so a hobby dump can
# never land on the same path as a work `cdev-…` one even though both accounts
# use the /tmp/claude-conversation-*.md namespace. That is deliberate: one
# viewer reads either account's conversation, and nothing has to be prefixed.
if [ -n "$ZELLIJ_SESSION_NAME" ]; then
    key=$(printf '%s' "${ZELLIJ_SESSION_NAME}${ZELLIJ_PANE_ID:+-p$ZELLIJ_PANE_ID}" | tr -c 'A-Za-z0-9._-' '_')
else
    key=$(printf '%s' "$PWD" | md5sum | cut -c1-8)
fi
conv="/tmp/claude-conversation-${key}.md"

# Debug: record every invocation so we can diagnose missing/misrouted writes.
# Off by default; set CLAUDE_DUMP_DEBUG=1 to enable (noisy under PostToolUse).
# Keyed like the dump itself, so two sessions debugging at once don't interleave.
logfile=/dev/null
[ -n "$CLAUDE_DUMP_DEBUG" ] && logfile="/tmp/claude-conversation-${key}.log"
if [ -n "$CLAUDE_DUMP_DEBUG" ]; then
{
  echo "=== $(date -Iseconds) ==="
  echo "ZELLIJ_SESSION_NAME=${ZELLIJ_SESSION_NAME:-<unset>}"
  echo "key=$key"
  echo "transcript=${transcript:-<none>}"
} >> "$logfile"
fi

vibe_record() {
    printf '%s' "$input" | jaq -c '
      def tool: (split(".") | last) as $leaf | if $leaf == "bash" then "Bash" else $leaf end;
      def short($max): walk(if type == "string" and length > $max then .[0:$max] + "…" else . end);
      if .hook_event_name == "pre_agent" then
        {type: "user", message: {role: "user", content: (.prompt // "")}}
      elif .hook_event_name == "post_llm" then
        {type: "assistant", message: {content: (
          [{type: "text", text: (.response_text // "")} | select(.text != "")]
          + [.tool_calls[]? | (.tool_name | tool) as $name
             | {type: "tool_use", id: .tool_call_id, name: $name,
                input: (.tool_input | if $name == "Bash" then . else short(600) end)}])}}
      else
        {type: "user", message: {role: "user", content: [
          {type: "tool_result", tool_use_id: .tool_call_id, is_error: (.tool_status != "success"),
           content: ((if (.tool_output | type) == "object" and (.tool_output | has("stdout")) then
                        [.tool_output.stdout, .tool_output.stderr,
                         (if (.tool_output.returncode // 0) != 0 then "exit code \(.tool_output.returncode)" else empty end)]
                        | map(select(. != null and . != "") | rtrimstr("\n")) | join("\n")
                      else .tool_output_text // .tool_error // "" end) | short(1000))}]}}
      end'
}

speaker=Claude
case "$event" in
    pre_agent | post_llm | post_tool)
        [ -z "$(printf '%s' "$input" | jaq -r '.parent_session_id // empty' 2>/dev/null)" ] || exit 0
        session=$(printf '%s' "$input" | jaq -r '.session_id // empty' 2>/dev/null | tr -cd 'A-Za-z0-9-')
        [ -n "$session" ] || exit 0
        speaker=Vibe
        transcript="/tmp/vibe-conversation-${session}.jsonl"
        umask 077
        exec 9>>"$transcript"
        flock 9
        vibe_record >&9 2>>"$logfile" || exit 0
        ;;
esac

[ -z "$transcript" ] && exit 0
[ -f "$transcript" ] || exit 0

# Render the transcript JSONL into a clean conversation: real user prompts,
# assistant prose, and compact tool-call markers. Consecutive same-role turns
# are merged so each speaker block gets a single header. Injected content
# (system reminders, command tags, caveats) and meta lines are skipped.
# Keep only the newest 2000 lines so the file stays bounded; pipefail ensures a
# jaq failure aborts before mv, rather than clobbering a good file with empty.
set -o pipefail
jaq -rs --arg event "$event" --arg lam "$last_msg" --arg speaker "$speaker" '
  (reduce (.[]
            | select(.type=="user")
            | (.message.content? // empty)
            | if type=="array" then .[] else empty end
            | select(.type=="tool_result")) as $tr
          ({};
           .[$tr.tool_use_id] = {
             text: ($tr.content
                    | if type=="string" then .
                      else [ .[]? | select(.type=="text") | .text ] | join("\n") end),
             err: ($tr.is_error // false)
           })) as $results
  | [ .[]
    | select((.isMeta // false) | not)
    | if .type=="user" and .message.role=="user" then
        (.message.content
          | if type=="string" then .
            else [ .[] | select(.type=="text") | .text ] | join("\n") end) as $t
        | select(
            ($t|gsub("\\s";"")) != ""
            and (($t|ltrimstr(" ")|startswith("<"))|not)
            and (($t|startswith("Caveat:"))|not))
        | {role:"user", text:$t}
      elif .type=="assistant" then
        ([ .message.content[]
            | if .type=="text" then .text
              elif .type=="tool_use" then
                ((.input // {}) as $i
                 | (if .name == "Bash" then
                      "_⚙️ Bash_\n\n```bash\n" + ($i.command // "") + "\n```"
                    else
                      ($i | walk(if type=="string" and (length > 500)
                                 then .[0:500] + "…" else . end)) as $i
                      | "_⚙️ " + .name + "_\n\n```json\n" + ($i | tojson) + "\n```"
                    end) as $call
                 | ($results[.id]) as $r
                 | $call
                   + (if ($r != null) and (($r.text | gsub("\\s";"")) != "")
                      then "\n\n" + (if $r.err then "_result (error):_" else "_result:_" end)
                           + "\n\n```\n"
                           + ($r.text | if (length > 800) then .[0:800] + "\n…[truncated]" else . end)
                           + "\n```"
                      else "" end))
              else empty end ] | join("\n\n")) as $a
        | select(($a|gsub("\\s";"")) != "")
        | {role:"assistant", text:$a}
      else empty end ]
  | reduce .[] as $m ([];
      if (length>0 and .[-1].role==$m.role)
      then .[0:-1] + [{role:$m.role, text:(.[-1].text + "\n\n" + $m.text)}]
      else . + [$m] end)
  | ($lam | gsub("^\\s+|\\s+$";"")) as $lamt
  | (if $event == "Stop" and $lamt != "" then
       if (length>0) and (.[-1].role=="assistant") and (.[-1].text | contains($lamt))
       then .
       elif (length>0) and (.[-1].role=="assistant")
       then .[0:-1] + [{role:"assistant", text:(.[-1].text + "\n\n" + $lamt)}]
       else . + [{role:"assistant", text:$lamt}]
       end
     else . end)
  | .[]
  | (if .role=="user" then "\n## 🧑 User\n\n" else "\n## 🤖 \($speaker)\n\n" end) + .text
' "$transcript" 2>>"$logfile" | tail -n 2000 > "${conv}.tmp" \
  && mv "${conv}.tmp" "$conv"

[ -n "$CLAUDE_DUMP_DEBUG" ] && echo "wrote=$conv" >> "$logfile"

exit 0
