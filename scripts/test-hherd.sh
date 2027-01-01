#!/usr/bin/env bash
# Self-test for `hherd`. Runs in a throwaway HOME with a stand-in `herdr` and
# `gh`, and prints one PASS/FAIL line per property. Exits non-zero when any fails.
set -uo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SANDBOX="$(mktemp -d)"
trap 'rm -rf "$SANDBOX"' EXIT
FAILED=0
ORIG_HOME="$HOME"
ORIG_PATH="$PATH"
BIN="$SANDBOX/bin"
mkdir -p "$BIN"
for tool in nu jaq; do
    for j in $(which -a "$tool" 2>/dev/null); do
        case "$j" in
            */mise/shims/*) ;;
            *) ln -s "$j" "$BIN/$tool"; break ;;
        esac
    done
    [ -e "$BIN/$tool" ] || ln -s "$(HOME="$ORIG_HOME" mise which "$tool")" "$BIN/$tool"
done
export HOME="$SANDBOX/home" PATH="$BIN:$ORIG_PATH" GIT_CONFIG_GLOBAL="$SANDBOX/gitconfig"
printf '[user]\nname = t\nemail = t@example.test\n[init]\ndefaultBranch = main\n' > "$GIT_CONFIG_GLOBAL"

NOTES="$HOME/fun_repos/hobby-mimisbrunnr"
P="$NOTES/notes/p"
WT="$HOME/fun_worktrees/p/t/one"
mkdir -p "$P/t/one" "$P/t/two" "$P/t/three" "$HOME/fun_repos" "$HOME/.config/nushell"
ln -s "$REPO/dotfiles/nushell/hwt.nu" "$REPO/dotfiles/nushell/hcdev.nu" "$HOME/.config/nushell/"
for t in one two three; do echo '{"done":false,"blocked":null}' > "$P/t/$t/task.json"; done
printf -- '---\ntitle: "p"\nworkers: 2\n---\n' > "$P/goals.md"

cat > "$BIN/herdr" <<HERDR
#!/usr/bin/env bash
echo "\$*" >> "$SANDBOX/herdr-calls"
case "\$1 \$2" in
    "workspace list") echo '{"result":{"workspaces":[{"label":"p","workspace_id":"w1"}]}}' ;;
    "tab list") cat "$SANDBOX/tabs" ;;
    "agent list") cat "$SANDBOX/agents" ;;
    "agent start") [ ! -e "$SANDBOX/asks" ] || { echo '{"error":{"code":"agent_not_ready"}}' >&2; exit 1; } ;;
    "tab create") echo '{"result":{"root_pane":{"pane_id":"w1:p9"},"tab":{"tab_id":"w1:t9"}}}' ;;
esac
HERDR
cat > "$BIN/gh" <<GH
#!/usr/bin/env bash
echo "\$*" >> "$SANDBOX/gh-calls"
[ "\$2" = view ] && cat "$SANDBOX/pr"
exit 0
GH
printf '#!/usr/bin/env bash\necho active\n' > "$BIN/systemctl"
chmod +x "$BIN/herdr" "$BIN/gh" "$BIN/systemctl"

check() {
    if [ "$2" = "$3" ]; then echo "PASS: $1"; else echo "FAIL: $1 (wanted '$3', got '$2')"; FAILED=1; fi
}
says() {
    case "$2" in *"$3"*) echo "PASS: $1" ;; *) echo "FAIL: $1 (wanted '$3' in '$2')"; FAILED=1 ;; esac
}
hherd() { "$REPO/bin/hherd" "$@" 2>&1; }
running() {
    local tabs='{"label":"coordinator","tab_id":"w1:t0"}' agents='{"tab_id":"w1:t0","pane_id":"w1:p0","agent_status":"idle"}' n=1
    for pair in "$@"; do
        tabs="$tabs,{\"label\":\"${pair%%=*}\",\"tab_id\":\"w1:t$n\"}"
        agents="$agents,{\"tab_id\":\"w1:t$n\",\"pane_id\":\"w1:p$n\",\"agent_status\":\"${pair#*=}\"}"
        n=$((n + 1))
    done
    echo "{\"result\":{\"tabs\":[$tabs]}}" > "$SANDBOX/tabs"
    echo "{\"result\":{\"agents\":[$agents]}}" > "$SANDBOX/agents"
}

git init -q --bare "$SANDBOX/p.git"
git clone -q "$SANDBOX/p.git" "$HOME/fun_repos/p" 2>/dev/null
git -C "$HOME/fun_repos/p" commit -q --allow-empty -m first
git -C "$HOME/fun_repos/p" push -q origin main
git init -q --bare "$SANDBOX/notes.git"
git -C "$NOTES" init -q
echo other > "$NOTES/notes/other.md"
git -C "$NOTES" remote add origin "$SANDBOX/notes.git"
git -C "$NOTES" add notes/p/goals.md && git -C "$NOTES" commit -q -m first && git -C "$NOTES" push -q -u origin main

running
says "a worker is started" "$(hherd worker one -p p)" "worker started"
check "a worker starts in the task's own worktree" "$(rg -c "tab create .*--cwd $WT --label one" "$SANDBOX/herdr-calls")" 1
check "a worker starts on /task-work" "$(rg -c 'agent start w-one .* /task-work' "$SANDBOX/herdr-calls")" 1
check "the worktree is on the branch named after the task" "$(git -C "$WT" branch --show-current)" one

running one=working
says "a task has one worker" "$(hherd worker one -p p)" "already has a worker"
running one=working two=working
says "the limit of goals.md holds" "$(hherd worker three -p p)" "2 of 2 workers"

running one=working two=done
says "wait names the worker that stopped" "$(hherd wait -p p --every 100ms)" "two: done"
running one=idle two=done
says "wait passes over workers already seen" "$(hherd wait -p p --every 100ms --seen two)" "one: idle"
running two=done
says "wait ends when nobody works" "$(hherd wait -p p --every 100ms --seen two)" "no worker is working"
running one=working
says "a working worker is not closed" "$(hherd close one -p p)" "still working"

echo '{"result":{"tabs":[]}}' > "$SANDBOX/tabs"
says "start opens the coordinator" "$(hherd start p)" "coordinator started"
check "the coordinator starts on /coordinate" "$(rg -c 'agent start c-p .* /coordinate' "$SANDBOX/herdr-calls")" 1
touch "$SANDBOX/asks"
says "a question while starting is not a failure" "$(hherd start p)" "coordinator started"
rm "$SANDBOX/asks"
running
before=$(rg -c 'agent start' "$SANDBOX/herdr-calls")
says "a running coordinator is not started again" "$(hherd start p --attach)" "already running"
check "nothing was started for it" "$(rg -c 'agent start' "$SANDBOX/herdr-calls")" "$before"
check "attach shows the coordinator's tab, then opens herdr" "$(tail -n 2 "$SANDBOX/herdr-calls" | tr '\n' '|')" "tab focus w1:t0||"

echo '{"phase":"implement"}' > "$P/t/one/build-task.json"
echo '{"done":true,"blocked":null}' > "$P/t/two/task.json"
hherd save p > /dev/null
check "save makes one commit per task" "$(git -C "$NOTES" log --format=%s origin/main | sort | head -4 | tr '\n' '|')" "first|p/t/one: implement|p/t/three: update issue|p/t/two: done|"
check "save leaves other projects' notes alone" "$(git -C "$NOTES" status --porcelain)" "?? notes/other.md"
git clone -q "$SANDBOX/notes.git" "$SANDBOX/elsewhere"
git -C "$SANDBOX/elsewhere" commit -q --allow-empty -m "from elsewhere" && git -C "$SANDBOX/elsewhere" push -q
echo more >> "$P/goals.md"
says "save takes in what another machine pushed" "$(hherd save p)" "other machine"
check "save pushes after that" "$(git -C "$NOTES" rev-list --count origin/main..main)" 0

sha=$(git -C "$WT" rev-parse HEAD)
pr() { echo "{\"url\":\"u\",\"state\":\"OPEN\",\"isDraft\":true,\"headRefOid\":\"$1\",\"mergeable\":\"MERGEABLE\",\"statusCheckRollup\":[$2]}" > "$SANDBOX/pr"; }
review() { printf -- '---\nverdict: %s\ncommit: "%s"\n---\n' "$1" "$2" > "$P/t/one/review.md"; }
merge() { (cd "$WT" && "$REPO/bin/hherd" merge 2>&1); }
green='{"name":"Tests","status":"COMPLETED","conclusion":"SUCCESS"}'
pr "$sha" "$green"
says "no merge without a review" "$(merge)" "verdict is missing"
review changes "$sha"; says "no merge against the review" "$(merge)" "verdict is changes"
review approve 0000000; says "no merge on a review of another commit" "$(merge)" "another commit"
review approve "$sha"
pr "$sha" '{"name":"Tests","status":"COMPLETED","conclusion":"FAILURE"}'; says "no merge on a failed check" "$(merge)" "Tests FAILURE"
pr "$sha" '{"name":"Tests","status":"IN_PROGRESS","conclusion":""}'; says "no merge on a running check" "$(merge)" "Tests IN_PROGRESS"
pr "$sha" ""; says "no merge without any check" "$(merge)" "no checks"
pr 1111111 "$green"; says "no merge of an unpushed branch" "$(merge)" "push first"
pr "$sha" "$green"
echo '{"phase":"land","waiting_on":"listen to it"}' > "$P/t/one/build-task.json"
says "no merge while the task waits for me" "$(merge)" "listen to it"
echo '{"phase":"land","waiting_on":null}' > "$P/t/one/build-task.json"
touch "$WT/stray"; says "no merge with uncommitted changes" "$(merge)" "uncommitted"; rm "$WT/stray"
check "a refused merge never reaches gh" "$(rg -c 'pr merge' "$SANDBOX/gh-calls")" ""
says "a green, approved pull request is merged" "$(merge)" "merged u"
check "the merge is pinned to the reviewed commit" "$(rg -c "pr merge u --rebase --match-head-commit $sha" "$SANDBOX/gh-calls")" 1

exit "$FAILED"
