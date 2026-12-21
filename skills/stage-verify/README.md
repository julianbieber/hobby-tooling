# Stage: verify

| Field        | Value |
| ------------ | ----- |
| Type         | skill |
| Install path | `~/.claude-hobby/commands/stage-verify.md` → `/stage-verify` |
| Owner        | @julianbieber |
| Dependencies | `/comment-pass`, `/structure`, `gh`; the `track-pr` hook; nushell `hwt aspect` |
| Status       | experimental |

## Description

Runs the change and the repo's tests, runs the repo's CI steps locally, passes
`/comment-pass` and `/structure`, commits, opens a **draft** PR and brings its
checks to green. What it ran and saw is `evidence.md`.

## It commits before land

`land` reads exactly what will merge, with CI already green. The PR is a draft
until I mark it ready. A change to an open PR is folded into the commit that
owns it, so the PR's history stays the commits I approved.

## Nothing reviews the code but me

`/comment-pass` enforces the comment rule and `/structure` counts the repo
against the standards it states. Neither forms an opinion about the change,
and there is no review pass over the diff: reading the change is what `land`
is for.

## A budget is never raised

With a `structure.hstruct`, a number the change improved is ratcheted and the
tightened budget lands in the same diff; a number it worsened is fixed, or
reported as a regression. Crossing a budget deliberately is a hand edit.

## The PR is recorded by the hook

`track-pr` writes a task's `prs.json`, and from an aspect worktree the aspect's
`aspect.json`, so the stage records only the URL in its own record.

## Installation

```bash
just install-skills
```
