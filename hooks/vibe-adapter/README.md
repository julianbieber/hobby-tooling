# vibe-adapter

**Events:** every Vibe hook type with a Claude Code counterpart
**Install:** `~/.claude-hobby/hooks/vibe-adapter.sh` (`just install-hooks`), registered in
`settings/vibe.hooks.toml`, which `just install-vibe` links to `~/.vibe/hooks.toml`

Runs the hobby hooks under Mistral Vibe. `vibe-adapter.sh <hook>` reads Vibe's payload,
runs `<hook>.sh` from the same directory with the event in Claude Code's shape, and turns
the hook's answer back into Vibe's. The hooks themselves are written once, against Claude's
payload, and do not know which agent ran them except through `HOBBY_AGENT=vibe`.

| Vibe | Claude Code |
| --- | --- |
| `session_start` | `SessionStart` (`source` kept) |
| `pre_agent` | `UserPromptSubmit` |
| `pre_tool` | `PreToolUse` |
| `post_tool` | `PostToolUse` |
| `post_agent` | `Stop` |
| `notification` | `Notification` |
| `session_end` | `SessionEnd` |
| `pre_llm`, `post_llm` | — (the hook does not run) |

Tool names lose their namespace and take Claude's spelling where there is one
(`file_system.bash` → `Bash`, `read_file` → `Read`, `write_file` → `Write`, `edit` →
`Edit`, `grep` → `Grep`); `tool_input` already uses Claude's argument names. A
`post_tool`'s output becomes `tool_response: {stdout, stderr, exit_code}`. Notification
types: `approval_requested` → `permission_prompt`, `question_asked` →
`elicitation_dialog`, `turn_failed` → `idle_prompt`; any other is passed as it is.

Back the other way: `hookSpecificOutput.additionalContext` →
`hook_specific_output.additional_context`, `systemMessage` → `system_message`, and a
`block` decision or an exit 2 → `{"decision": "deny", "reason": …}`. Always exits 0.

Claude's `PermissionRequest` has no Vibe event, so `edit-before-execute` does not run
under Vibe.

`./test.sh` runs the translation against a probe hook.
