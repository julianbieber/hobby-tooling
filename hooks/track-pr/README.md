# track-pr

**Event:** PostToolUse (matcher `Bash`)
**Install:** `~/.claude-hobby/hooks/track-pr.sh`

When a `gh pr create` succeeds inside a hobby task, records the PR so `hdash`
and `hwt` can show its live status:

- from a task worktree (`~/fun_worktrees/PROJECT/TOPIC/TASK`), appended to
  `notes/<project>/<topic>/<task>/prs.json`, deduplicated by URL;
- from an aspect worktree (`~/fun_aspects/PROJECT/TOPIC/TASK/NAME`), written as
  `pr` into that aspect's `aspect.json`. An `open` or `active` aspect moves to
  `pr`, and every task named in the aspect's `blocks` is set to wait on the PR
  (`hwt block --pr`).

Effect-only: never blocks, never commits the notes repo.
