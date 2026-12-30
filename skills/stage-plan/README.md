# Stage: plan

| Field        | Value |
| ------------ | ----- |
| Type         | skill |
| Install path | `~/.claude-hobby/commands/stage-plan.md` → `/stage-plan` |
| Owner        | @julianbieber |
| Dependencies | the `hwt` and `session-mail` MCP servers |
| Status       | experimental |

## Description

Writes the short plan the implementation works from, after waiting for the
aspects this one comes after and bringing the branch onto its base.

## A plan file and a live todo list

`implement` works from a short `plan-<date>-<slug>.md` in the aspect's record
dir, and its steps seed `todo` in `build-task.json`, which `hdash` and `htab`
show.

## Written after the wait

An aspect that comes after others has asked its questions already, in `frame`.
The plan is written once those aspects have finished and the branch stands on
a base that holds them, so there is no plan written against a base that then
moves. A landed commit that contradicts the agreed interface or my page is put
to me.

## Installation

```bash
just install-skills
```
