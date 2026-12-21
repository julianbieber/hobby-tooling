# Stage: land

| Field        | Value |
| ------------ | ----- |
| Type         | skill |
| Install path | `~/.claude-hobby/commands/stage-land.md` → `/stage-land` |
| Owner        | @julianbieber |
| Dependencies | `/hmml-extract`, `gh`; nushell `hwt aspect` |
| Status       | experimental |

## Description

My second sitting on a code aspect, on a draft PR whose CI is green: what
changes for a user, my page against the code, the choices taken while
implementing, and what needs my decision. It is printed again after every
change I ask for, until I say `approve`. The merge is mine, unless I said in
the session that the PR may merge once green
(`notes/hobby-tooling/llm_workflow/drop_auto_mode/business-context.md`,
`## self-merge-permission`).

## Layered

It prints an overview, and `design`, `diff`, `messages` and `delta` zoom in: I
want to follow a change at different levels
(`notes/hobby-tooling/skills/review_too_strict/business-context.md`,
`## intent-understanding`).

## The delta is a zoom

`/hmml-extract --against <merge-base>` writes one `delta-<branch>.hmml`, the
touched units' walks with each changed step marked and linked to the diff. It
is derived, never edited, and produced on request, because the comparison with
my page leads this stage.

## Installation

```bash
just install-skills
```
