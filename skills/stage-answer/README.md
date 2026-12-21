# Stage: answer

| Field        | Value |
| ------------ | ----- |
| Type         | skill |
| Install path | `~/.claude-hobby/commands/stage-answer.md` → `/stage-answer` |
| Owner        | @julianbieber |
| Dependencies | `/research`, `hresearch`; nushell `hwt aspect` |
| Status       | experimental |

## Description

Answers a research aspect's question into `findings.md`: through `/research`
when the answer is in a library's docs, by reading the code and spiking in the
aspect's worktree when only the code can tell. Every line of evidence is
something verified; what could not be verified is an open question.

No code goes into the task from here and no PR opens.

## Installation

```bash
just install-skills
```
