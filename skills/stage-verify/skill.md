---
name: stage-verify
description: Stage verify of a code aspect — run the change, run CI locally, pass the comments and the standards, commit, open a draft PR and bring its checks to green
allowed-tools: Skill, Read, Write, Edit, mcp__hwt__task_here, mcp__hwt__aspect_stage, Bash(hobby-struct-parser:*), Bash(pwd:*), Bash(date:*), Bash(ls:*), Bash(rg:*), Bash(jaq:*), Bash(git status:*), Bash(git diff:*), Bash(git log:*), Bash(git merge-base:*), Bash(git rev-parse:*), Bash(git add:*), Bash(git commit:*), Bash(git push:*), Bash(git -c sequence.editor=true rebase:*), Bash(git rebase --abort:*), Bash(gh pr list:*), Bash(gh pr view:*), Bash(gh pr create:*), Bash(gh pr edit:*), Bash(gh pr checks:*), Bash(gh run list:*), Bash(gh run view:*), Bash(gh run rerun:*), Bash(gh repo view:*), Bash(cargo:*), Bash(just:*)
---

| | |
|---|---|
| **runs in** | a code aspect with a change in its worktree |
| **reads** | the diff; `decisions.md`; the task's `business-context.md` |
| **writes** | commits on the aspect's branch; a draft PR; `evidence.md` in the record dir; `pr` and `ci_rounds` in the record |
| **stops** | only for a CI failure that is not the diff's own, or checks still pending after forty minutes |
| **next** | `land` |

Tools named without a server are the `hwt` MCP server's.
`task_here` gives the record dir, `base` and `name`. When the
record's `phase` is not `verify`, I asked for this stage by itself: leave the
record's `phase` alone.

**Reading the code is mine.** Nothing here reviews the diff: `/comment-pass`
looks at the comments and `/structure` counts. Add no review pass and print no
critique of your own change.

In order, each result appended to `evidence.md` (front matter `title: "TASK —
Evidence"`, `created`, tag `evidence`) as the command and what it showed:

1. **Run it.** The app or the affected flow end to end, and the repo's own
   test command. An exit code is not a result: check the output a user would
   see.
2. **CI locally.** For every job in `.github/workflows/*.y{a,}ml` triggered by
   `pull_request` or `push`, its `run:` steps in order from the worktree root,
   with the job's `env:` and each step's `working-directory:`; a matrix once.
   Skip `uses:` steps and steps needing `secrets.`, `services:` or another OS,
   and list them under `## Skipped locally`. A failing step is fixed like a
   failing test.
3. **Comments.** `/comment-pass` over the branch diff. Its shape-decision notes
   go into the commit message; what it declined goes under `## For land`.
4. **Standards.** With a `structure.hstruct`, `/structure`: slack → ratchet,
   and the tightened budget joins the diff; exceeded → fix what this change
   added (`--detail`) and re-run; not fixable → a regression under
   `## For land`, never a raised budget. A `review:` standard whose subject the
   change touches is listed there too.
5. **Commit**, on the aspect's branch only. Messages follow
   `~/.claude-hobby/CLAUDE.md`: terse, a record of the decisions, and a reason
   only from my prompts, `business-context.md` or a fact verified here. A
   reason you were not given is written `why: ?` under `## For land`, never
   invented.
6. **Draft PR.** `git push -u origin HEAD`, then
   `gh pr create --draft --base <base> --title '<title>' --body '<body>'`, in
   the PR shape of `~/.claude-hobby/CLAUDE.md`: the three sections, the test
   bullets taken from what step 1 ran. Record `pr`. The `track-pr` hook records
   it for the task — `prs.json`, or in a named aspect `pr` and `state: pr` in
   `aspect.json`; where it did not, write that yourself (never a PR's state).
7. **CI on the PR.** `gh pr checks <url> --watch --interval 30`, the shell
   tool's timeout at ten minutes, at most four calls; then a stop, `checks
   still pending`. `no checks reported` with workflows present:
   `gh run list --commit <sha>` — a run listed means watch again, none means
   green. A failure, read with `gh run view <id> --log-failed`, is one of:
   - **the diff's own** → repair, run the step locally, `/comment-pass` over
     the repair, fold it into the commit that owns it, push;
   - **the runner died** → `gh run rerun --failed <id>`;
   - **the base is red there too**
     (`gh run list --branch <base> --workflow <w> --limit 1 --json conclusion`)
     → a stop, `not mine`;
   - **a pin no longer resolves** → a stop, `decision`.

   A repair or rerun increments `ci_rounds`; at 3, the next failure is a stop.
   A stop prints the PR, the case, the check and at most three log lines.

**A change to an open PR is folded**, never stacked: `git commit --fixup`,
`git -c sequence.editor=true rebase -i --autosquash`, and
`git push --force-with-lease --force-if-includes`. Nothing is pushed to the
default branch.

## Exit

Green → `aspect_stage(stage: "land")`, load `stage-land` in the same turn.
