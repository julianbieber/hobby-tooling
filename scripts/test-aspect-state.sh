#!/usr/bin/env bash
# Self-test for what a split task reads about its aspects and follow-ups. Runs in
# a throwaway HOME with a stand-in `gh` and `chobby`, and prints one PASS/FAIL line
# per property. Exits non-zero when any fails.
set -uo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SANDBOX="$(mktemp -d)"
trap 'rm -rf "$SANDBOX"' EXIT
FAILED=0

ORIG_PATH="$PATH"
export HOME="$SANDBOX/home"
export GIT_CONFIG_GLOBAL=/dev/null
BIN="$SANDBOX/bin"
export PATH="$BIN:$PATH"
NOTES="$HOME/fun_repos/hobby-mimisbrunnr/notes"
TASK_NOTES="$NOTES/p/t/parent"
FOLLOW="$NOTES/other/t/follow"
ASPECT="$TASK_NOTES/aspects/code-one"
ASPECT_WT="$HOME/fun_aspects/p/t/parent/code-one"
PR="https://example.test/o/r/pull/7"

mkdir -p "$BIN" "$ASPECT" "$ASPECT_WT" "$FOLLOW" "$HOME/fun_worktrees/p/t/parent" "$HOME/fun_repos/p/.git" "$HOME/fun_repos/other/.git"
echo '{"done":false,"blocked":null}' > "$TASK_NOTES/task.json"
echo '{"done":false,"blocked":null,"backlog":true}' > "$FOLLOW/task.json"

cat > "$BIN/gh" <<GH
#!/usr/bin/env bash
echo call >> "$SANDBOX/gh-calls"
cat "$SANDBOX/gh-state"
GH
cat > "$BIN/chobby" <<'CHOBBY'
#!/usr/bin/env bash
printf '%s\n' "$*"
CHOBBY
chmod +x "$BIN/gh" "$BIN/chobby"
for j in $(PATH="$ORIG_PATH" which -a jaq 2>/dev/null); do
    case "$j" in
        */mise/shims/*) ;;
        *) ln -s "$j" "$BIN/jaq"; break ;;
    esac
done

hwt() { nu -n -c "use $REPO/dotfiles/nushell/hwt.nu *; $1"; }
check() {
    if [ "$2" = "$3" ]; then
        echo "PASS: $1"
    else
        echo "FAIL: $1 (wanted '$3', got '$2')"
        FAILED=1
    fi
}
gh_calls() { wc -l < "$SANDBOX/gh-calls" 2>/dev/null | tr -d ' ' ; }
blocked_state() { hwt 'hwt blocked | where task == "follow" | get 0.state'; }

echo OPEN > "$SANDBOX/gh-state"
hwt "hwt block --pr $PR --task follow --project other" >/dev/null
check "block --pr names another project's task and reads the state" "$(jaq -r '.blocked.pr_state' "$FOLLOW/task.json")" OPEN
check "block keeps the task's other keys" "$(jaq -r '.backlog' "$FOLLOW/task.json")" true
check "an open PR reads as blocked" "$(blocked_state)" blocked

echo MERGED > "$SANDBOX/gh-state"
check "a merged PR reads as ready" "$(blocked_state)" ready
check "the merged state is written to task.json" "$(jaq -r '.blocked.pr_state' "$FOLLOW/task.json")" MERGED
before=$(gh_calls)
blocked_state >/dev/null
check "a merged PR is not asked about again" "$(gh_calls)" "$before"

hwt 'hwt unblock --task follow --project other' >/dev/null
check "unblock names another project's task" "$(jaq -r '.blocked' "$FOLLOW/task.json")" null

echo CLOSED > "$SANDBOX/gh-state"
hwt "hwt block --pr $PR --task follow --project other" >/dev/null
check "a closed PR holds the block" "$(blocked_state)" blocked
before=$(gh_calls)
blocked_state >/dev/null
check "a closed PR is not asked about again" "$(gh_calls)" "$before"

aspect_json() { printf '%s' "$1" > "$ASPECT/aspect.json"; }
aspect_json "{\"kind\":\"code\",\"state\":\"pr\",\"pr\":\"$PR\"}"
echo MERGED > "$SANDBOX/gh-state"
check "aspect list shows the PR's live state" "$(hwt 'hwt aspect list --task parent --project p | get 0.pr_state')" MERGED
if hwt 'hwt done parent --project p' >/dev/null 2>&1; then r=done; else r=refused; fi
check "done refuses an aspect still at pr" "$r" refused

aspect_json "{\"kind\":\"code\",\"state\":\"done\",\"pr\":\"$PR\",\"outcome\":\"shipped\",\"open_items\":[{\"text\":\"web\",\"issue\":null}]}"
check "aspect list shows the outcome" "$(hwt 'hwt aspect list --task parent --project p | get 0.outcome')" shipped
check "aspect list shows open items" "$(hwt 'hwt aspect list --task parent --project p | get 0.open_items.0.text')" web
hwt 'hwt done parent --project p' >/dev/null
check "done passes once every aspect is finished" "$(jaq -r '.done' "$TASK_NOTES/task.json")" true

done_result() {
    hwt 'hwt undone parent --project p' >/dev/null
    if hwt "hwt done parent --project p ${1:-}" >/dev/null 2>&1; then echo done; else echo refused; fi
}
echo OPEN > "$SANDBOX/gh-state"
check "done refuses while an aspect's PR is open" "$(done_result)" refused
echo CLOSED > "$SANDBOX/gh-state"
check "done refuses when no PR merged" "$(done_result)" refused
check "done -f passes with no PR merged" "$(done_result -f)" done
aspect_json '{"kind":"research","state":"reported"}'
echo MERGED > "$SANDBOX/gh-state"
check "done passes a task with no PR whose aspects are finished" "$(done_result)" done
rm -rf "$ASPECT"
check "done refuses a task with no PR and no aspect" "$(done_result)" refused
mkdir -p "$ASPECT"
aspect_json '{"kind":"research","state":"reported"}'
printf '[{"url":"%s"}]' "$PR" > "$TASK_NOTES/prs.json"
jaq '.backlog = true' "$TASK_NOTES/task.json" > "$SANDBOX/meta" && mv "$SANDBOX/meta" "$TASK_NOTES/task.json"
check "done passes on a merged PR from prs.json" "$(done_result)" done
check "done keeps the backlog mark" "$(jaq -r '.backlog' "$TASK_NOTES/task.json")" true
check "done writes no dropped mark" "$(jaq -r '.dropped' "$TASK_NOTES/task.json")" null
echo OPEN > "$SANDBOX/gh-state"
check "done --dropped passes with a PR open" "$(done_result --dropped)" done
check "done --dropped writes the dropped mark" "$(jaq -r '.dropped' "$TASK_NOTES/task.json")" true
hwt 'hwt undone parent --project p' >/dev/null
check "undone clears the dropped mark" "$(jaq -r '.dropped' "$TASK_NOTES/task.json")" null

agent_args() { nu -c "source $REPO/dotfiles/nushell/hcdev.nu; $2" | awk -v cmd="command=\"$1\"" 'index($0, cmd) { n++; a[n] = ""; open = /\{$/; next } open && /args/ { split($0, q, "\""); a[n] = q[2]; open = 0 } END { for (i = 1; i <= n; i++) printf "%s%s", (i > 1 ? "," : ""), a[i] }'; }
check "an aspect tab starts chobby with /task-pickup" "$(agent_args chobby 'hcdev-tab-layout editor claude')" /task-pickup
check "a task session starts its own tab bare and its aspect tabs with /task-pickup" "$(agent_args chobby 'hcdev-task-layout parent [{name: a, dir: /tmp}] claude claude')" ,/task-pickup
check "a Vibe aspect tab starts vibe with /task-pickup" "$(agent_args vibe 'hcdev-tab-layout claude vibe')" /task-pickup
check "a Vibe task session runs vibe in every tab, as Claude's does" "$(agent_args vibe 'hcdev-task-layout parent [{name: a, dir: /tmp}] editor vibe')" ,/task-pickup
check "a Vibe session runs no chobby" "$(agent_args chobby 'hcdev-task-layout parent [{name: a, dir: /tmp}] editor vibe')" ""

hwt 'hwt aspect new second --kind code --goal g --after code-one --task parent --project p' >/dev/null
check "aspect new records what the aspect follows" "$(jaq -c '.after' "$TASK_NOTES/aspects/second/aspect.json")" '["code-one"]'
check "aspect list shows what an aspect follows" "$(hwt 'hwt aspect list --task parent --project p | where name == second | get 0.after.0')" code-one
hwt 'hwt aspect new third --after nope --task parent --project p' >/dev/null 2>&1
check "aspect new refuses to follow an aspect the task does not have" "$(test -e "$TASK_NOTES/aspects/third" && echo created || echo refused)" refused
rm -rf "$TASK_NOTES/aspects/second"

here() { (cd "$1" && hwt "hwt aspect here | get $2"); }
aspect_json '{"kind":"code","state":"active","base":"dev","after":["x"]}'
check "a task worktree is the task's unnamed aspect, recorded in the task's notes" "$(here "$HOME/fun_worktrees/p/t/parent" record)" "$TASK_NOTES"
check "an aspect worktree's record is the aspect's notes dir" "$(here "$ASPECT_WT" record)" "$ASPECT"
check "an aspect's base is the one it names" "$(here "$ASPECT_WT" base)" dev
check "an aspect with no brief.md has no brief" "$(here "$ASPECT_WT" 'brief | to json')" null
(cd "$ASPECT_WT" && hwt "hwt aspect stage frame --waiting-on 'answer round 1'" >/dev/null)
since=$(jaq -r '.phase_since' "$ASPECT/build-task.json")
check "aspect stage writes the stage and what it waits on" "$(jaq -r '.phase + " / " + .waiting_on' "$ASPECT/build-task.json")" "frame / answer round 1"
jaq '.todo = [{"text":"a","status":"pending"}]' "$ASPECT/build-task.json" > "$SANDBOX/rec" && mv "$SANDBOX/rec" "$ASPECT/build-task.json"
(cd "$ASPECT_WT" && hwt "hwt aspect stage frame" >/dev/null)
check "aspect stage clears the wait, keeps the other keys and the time the stage began" "$(jaq -r '(.waiting_on | tostring) + " " + .todo[0].text + " " + (.phase_since == $s | tostring)' --arg s "$since" "$ASPECT/build-task.json")" "null a true"
rm -f "$ASPECT/build-task.json"

aspect_json '{"kind":"code","state":"active"}'
check "an aspect's tab opens that aspect's understanding page" "$("$REPO/bin/zj-understanding" path '○ code-one · frame' "$HOME/fun_worktrees/p/t/parent")" "$ASPECT/understanding.md"
check "the task's own tab opens the task's understanding page" "$("$REPO/bin/zj-understanding" path 'parent · land' "$ASPECT_WT/src")" "$TASK_NOTES/understanding.md"

mkdir -p "$HOME/.config/nushell"
ln -s "$REPO/dotfiles/nushell/hwt.nu" "$HOME/.config/nushell/hwt.nu"
ln -s "$REPO/dotfiles/nushell/hcdev.nu" "$HOME/.config/nushell/hcdev.nu"
track_pr() { printf '{"tool_name":"Bash","tool_input":{"command":"gh pr create --draft"},"tool_response":{"stdout":"https://github.com/o/r/pull/9"},"cwd":"%s"}' "$1" | "$REPO/hooks/track-pr/hook.sh"; }
echo OPEN > "$SANDBOX/gh-state"
hwt 'hwt unblock --task follow --project other' >/dev/null
aspect_json '{"kind":"code","state":"active","blocks":["other/follow"]}'
track_pr "$ASPECT_WT"
check "a PR opened in an aspect worktree is recorded in its aspect.json" "$(jaq -r '.state + " " + .pr' "$ASPECT/aspect.json")" "pr https://github.com/o/r/pull/9"
check "a PR opened in an aspect worktree blocks the tasks waiting on the aspect" "$(jaq -r '.blocked.pr' "$FOLLOW/task.json")" https://github.com/o/r/pull/9
rm -f "$TASK_NOTES/prs.json"
track_pr "$HOME/fun_worktrees/p/t/parent"
check "a PR opened in a task worktree is recorded in prs.json" "$(jaq -r '.[0].url' "$TASK_NOTES/prs.json")" https://github.com/o/r/pull/9
rm -f "$TASK_NOTES/prs.json"
mv "$SANDBOX/gh-state" "$SANDBOX/gh-state.off"
track_pr "$HOME/fun_worktrees/p/t/parent"
check "a PR URL gh cannot resolve is not recorded" "$(test -e "$TASK_NOTES/prs.json" && echo recorded || echo skipped)" skipped
mv "$SANDBOX/gh-state.off" "$SANDBOX/gh-state"
hwt 'hwt unblock --task follow --project other' >/dev/null

hook_out() { printf '{"cwd":"%s"}' "$HOME/fun_worktrees/p/t/parent" | "$REPO/hooks/task-context/hook.sh"; }
case "$(hook_out)" in
    *"hwt aspect list"*) r=yes ;;
    *) r=no ;;
esac
check "the session-start context names the status rule" "$r" yes

aspect_json '{"kind":"code","state":"pr"}'
aspect_ctx="$(printf '{"cwd":"%s"}' "$ASPECT_WT" | "$REPO/hooks/task-context/hook.sh")"
case "$aspect_ctx" in
    *"aspect **code-one**"*"aspects/code-one"*"kind=code, state=pr"*"Task status: done=false"*) r=yes ;;
    *) r=no ;;
esac
check "an aspect worktree's session-start context names the aspect, its notes and the task" "$r" yes

exit "$FAILED"
