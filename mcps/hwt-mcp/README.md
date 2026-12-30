# hwt-mcp

| Field        | Value                                                                  |
| ------------ | ---------------------------------------------------------------------- |
| Type         | mcp (Rust source + binary)                                             |
| Install path | `~/.cargo/bin/hobby-hwt-mcp`, registered as `hwt`                      |
| Dependencies | `nu`, the installed `hwt.nu` and `hcdev.nu`, `hrun`, `happ`, `git`, `gh`, `zellij`, `alacritty` |

Lets an agent manage hobby tasks, their aspects and their terminal sessions by tool call
instead of by composing shell commands.

## Tools

| | |
| --- | --- |
| tasks | `task_here`, `task_list`, `topic_list`, `task_git_status`, `orphan_list`, `task_new`, `task_from_pr`, `task_restore`, `task_remove`, `task_done`, `task_undone`, `task_block`, `task_unblock` |
| aspects | `aspect_list`, `aspect_new`, `aspect_start`, `aspect_close`, `aspect_stage` |
| sessions | `session_list`, `session_open`, `session_close` |
| helpers | `run_pane_send`, `run_pane_set`, `run_pane_show` (`hrun`), `app_start`, `app_stop` (`happ`) |

- A result is `{"result": …, "messages": […]}`, the messages being what the command printed. An
  error is the command's own message.
- Without `task`, a tool means the task of the directory the session was started in, wherever
  the agent's shell has moved since.
- `task` is an exact name. A miss names similar tasks.
- `forget`, `sweep`, `sync`, `refresh`, `prune`, `sessions`, `zclean` and every `--force` have
  no tool. Neither have commands that only move a shell or take over a terminal.

The commands are the nu functions as installed, so editing `hwt.nu` or `hcdev.nu` takes effect
at the next call.

## Install

`just install-mcps` builds it and registers it for Claude; `just install-vibe` registers it for
Vibe. A session that is already running gets it after a restart.
