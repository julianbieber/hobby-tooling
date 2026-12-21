# Hobby Worktree Management for Claude Code Development
#
# Ported from the work `wt` module, restructured for single-repo hobby tasks.
#
# Structure:
#   ~/fun_repos/<project>                       - main repositories
#   ~/fun_worktrees/<project>/<topic>/<task>    - the worktree ITSELF
#   .../hobby-mimisbrunnr/notes/<p>/<t>/<task>  - task notes
#
# The task directory is the worktree, not a container of worktrees. That is the
# one structural difference from the work module, and it is why `wt add` has no
# counterpart here: a hobby task cannot gain a second repo.
#
# Usage:
#   hwt new <task> -p <project> -t <topic>  - create a task worktree
#   hwt go <task>                           - cd to a worktree
#   hwt tree                                - project/topic/task overview
#   hwt rm <task>                           - remove worktree (keeps notes)
#   hwt sweep                               - remove every done task's worktree

const WORKTREE_BASE = "~/fun_worktrees" | path expand
const PROJECTS_BASE = "~/fun_repos" | path expand
const NOTES_REPO = "~/fun_repos/hobby-mimisbrunnr" | path expand
const NOTES_BASE = $NOTES_REPO | path join "notes"

# `hwt sessions` opens hcdev sessions, so it needs the session name for a task
# and the detached-terminal launcher. Imported rather than re-derived: the name
# is clamped to what zellij's socket path allows, and the launcher strips the
# zellij env vars and redirects the terminal's stdio — a second copy of either
# rule would silently drift from what hcdev actually does.
use hcdev.nu [hcdev-session-name hcdev-session-live zclean hcdev-spawn-window hcdev-aspect-worktree hcdev-aspect-notes hcdev-aspect-of-path "hcdev tab"]

# Main hwt command - shows help.
# Named `main` rather than `hwt`: a nushell module cannot export a command with
# the same name as the module, and `use hwt.nu *` exposes `main` as `hwt`.
export def main [] {
    print "Hobby worktree management for task-based development"
    print ""
    print "Usage: hwt <command>"
    print ""
    print "Commands:"
    print "  hwt new <task> -p <proj> -t <topic> [-b base]  Create a task worktree"
    print "  hwt pr <url> [-t <topic>]                      Create a worktree from a GitHub PR URL"
    print "  hwt list [-p <proj>] [-t <topic>]              List all worktrees"
    print "  hwt projects                                   List projects with task counts"
    print "  hwt topics [-p <proj>]                         List topics with task counts"
    print "  hwt tasks                                      List all tasks"
    print "  hwt tree                                       Tree view: project / topic / task"
    print "  hwt go <task> [-p <proj>]                      Navigate to a worktree"
    print "  hwt status                                     Git status of all worktrees"
    print "  hwt sync [-p <proj>]                           Pull repos, rebase+push worktrees, /sync-notes"
    print "  hwt orphans                                    Worktrees with no task.json"
    print "  hwt rm <task> [-p <proj>] [-f]                 Remove worktree (keeps notes)"
    print "  hwt sweep [-n]                                 zclean, then remove every done task's worktree"
    print "  hwt restore <task> [-p <proj>] [-t <topic>]    Re-create a removed worktree"
    print "  hwt forget <task> [-p <proj>] [-t <topic>] [-a]  Purge task metadata (-a: whole notes dir)"
    print "  hwt done [task] [--dropped] [-f] / undone [task]  Mark task done (PRs merged) or dropped / active"
    print "  hwt block [-u <date>] [-r <reason>] [--pr <url>] [--task <t>] [-p <proj>]  Mark a task blocked"
    print "  hwt unblock [--task <t>] [-p <proj>]           Unblock a task"
    print "  hwt blocked                                    List blocked + ready tasks, re-reading open PRs"
    print "  hwt prune                                      Clean stale worktree references"
    print "  hwt refresh [-n]                               Fetch/pull default branch on all repos"
    print "  hwt agent <task> [--agent vibe]                Start Claude (hobby account), or Vibe, in a worktree"
    print "  hwt sessions [-n]                              Open an hcdev session per open task"
    print "  hwt aspect new <name> [-g <goal>] [-k code|research] [-b <base>]  Aspect of this task: notes only, not started"
    print "  hwt aspect start <name> [--no-tab]             Cut its worktree from the current base, open its tab"
    print "  hwt aspect list [--task <t>]                   A task's aspects"
    print "  hwt aspect close <name> [--task <t>] [-f]      Remove an aspect's worktree, keep its notes"
    print ""
    print "Structure:"
    print $"  ($PROJECTS_BASE)/<project>                       Main repositories"
    print $"  ($WORKTREE_BASE)/<project>/<topic>/<task>        The worktree itself"
    print $"  ($NOTES_BASE)/<project>/<topic>/<task>           Task notes"
    print ""
    print "A task exists because its notes dir holds a task.json. The worktree is a"
    print "checkout it may or may not currently have."
}

def ensure-worktree-dir [] {
    if not ($WORKTREE_BASE | path exists) {
        mkdir $WORKTREE_BASE
    }
}

def ensure-notes-dir [project: string, topic: string, task: string] {
    let notes_dir = ($NOTES_BASE | path join $project $topic $task)
    if not ($notes_dir | path exists) {
        mkdir $notes_dir
        print $"Created notes dir: ($notes_dir)"
    }
    $notes_dir
}

def task-meta-path [project: string, topic: string, task: string] {
    $NOTES_BASE | path join $project $topic $task "task.json"
}

def task-parts-from-path [task_path: path] {
    let expanded = ($task_path | path expand)
    if not ($expanded | str starts-with $"($WORKTREE_BASE)/") { return null }
    let parts = ($expanded | str replace $"($WORKTREE_BASE)/" "" | split row "/")
    if ($parts | length) < 3 { return null }
    { project: ($parts | get 0), topic: ($parts | get 1), task: ($parts | get 2) }
}

def read-task-meta [project: string, topic: string, task: string] {
    let default = { done: false, blocked: null }
    let f = (task-meta-path $project $topic $task)
    if not ($f | path exists) { return $default }
    let parsed = (try { open --raw $f | from json } catch { null })
    if not (($parsed | describe) | str starts-with 'record') { return $default }
    let meta = {
        done: ($parsed.done? | default false)
        blocked: ($parsed.blocked? | default null)
    }
    let backlog = ($parsed.backlog? | default null)
    let meta = if $backlog == null { $meta } else { $meta | insert backlog $backlog }
    let dropped = ($parsed.dropped? | default false)
    if $dropped { $meta | insert dropped true } else { $meta }
}

def write-task-meta [project: string, topic: string, task: string, meta: record] {
    ensure-notes-dir $project $topic $task | ignore
    $meta | to json --indent 2 | save -f (task-meta-path $project $topic $task)
}

def meta-set-done [project: string, topic: string, task: string, done: bool, dropped: bool = false] {
    let meta = (read-task-meta $project $topic $task | upsert done $done | reject -o dropped)
    write-task-meta $project $topic $task (if $dropped { $meta | insert dropped true } else { $meta })
}

def meta-set-blocked [project: string, topic: string, task: string, blocked: any] {
    let meta = (read-task-meta $project $topic $task)
    write-task-meta $project $topic $task ($meta | upsert blocked $blocked)
}

def is-git-repo [dir: path] {
    ($dir | path join ".git") | path exists
}

def ref-exists [repo: path, ref: string] {
    (do -i { ^git -C $repo rev-parse --verify --quiet $ref } | complete).exit_code == 0
}

def is-task-done [task_path: path] {
    let parts = (task-parts-from-path $task_path)
    if $parts == null { return false }
    (read-task-meta $parts.project $parts.topic $parts.task).done
}

def task-block-info [task_path: path] {
    let parts = (task-parts-from-path $task_path)
    if $parts == null { return null }
    let blocked = (read-task-meta $parts.project $parts.topic $parts.task).blocked
    if $blocked == null { return null }
    let until = ($blocked.until? | default null)
    let reason = ($blocked.reason? | default null)
    let pr = ($blocked.pr? | default null)
    let pr_state = ($blocked.pr_state? | default null)
    let today = (date now | format date "%Y-%m-%d")
    let ready = ($pr_state == "MERGED") or (($until | is-not-empty) and ($today >= $until))
    { until: $until, reason: $reason, pr: $pr, pr_state: $pr_state, ready: $ready }
}

def pr-state [url: string] {
    let out = (do -i { ^gh pr view $url --json state -q .state } | complete)
    if $out.exit_code == 0 { $out.stdout | str trim } else { null }
}

def refresh-block-pr [t: record] {
    let blocked = (read-task-meta $t.project $t.topic $t.task).blocked
    if $blocked == null or ($blocked.pr? | default null) == null { return }
    if ($blocked.pr_state? | default null) in ["MERGED" "CLOSED"] { return }
    let state = (pr-state $blocked.pr)
    if $state != null and $state != ($blocked.pr_state? | default null) {
        meta-set-blocked $t.project $t.topic $t.task ($blocked | upsert pr_state $state)
    }
}

def task-state [task_path: path] {
    if (is-task-done $task_path) { return "done" }
    let b = (task-block-info $task_path)
    if $b == null { return "active" }
    if $b.ready { "ready" } else { "blocked" }
}

def tasks-all-done [tasks: list] {
    if ($tasks | is-empty) { return false }
    ($tasks | all {|t| $t.done })
}

def session-running [lines: list, session: string] {
    let m = ($lines | where { $in | str starts-with $"($session) " })
    if ($m | is-empty) { false } else { not (($m | first) | str contains "EXITED") }
}

def flag-from-context [context: string, names: list<string>] {
    let parts = ($context | str trim | split row " " | where { $in != "" })
    let hit = ($parts | window 2 | where { ($in | first) in $names })
    if ($hit | is-empty) { return null }
    try { $hit | first | get 1 } catch { null }
}

def notes-task-dirs [] {
    if not ($NOTES_BASE | path exists) { return [] }
    try {
        glob $"($NOTES_BASE)/*/*/*/task.json" --no-dir --no-symlink
        | each {|f|
            let rel = ($f | path dirname | path relative-to $NOTES_BASE | path split)
            { project: ($rel | get 0), topic: ($rel | get 1), task: ($rel | get 2) }
        }
    } catch { [] }
}

def notes-topic-dirs [] {
    if not ($NOTES_BASE | path exists) { return [] }
    try {
        glob $"($NOTES_BASE)/*/*" --no-file --no-symlink
        | each {|d|
            let rel = ($d | path relative-to $NOTES_BASE | path split)
            { project: ($rel | get 0), topic: ($rel | get 1) }
        }
    } catch { [] }
}

def known-tasks [] {
    notes-task-dirs
    | each {|t|
        let path = ($WORKTREE_BASE | path join $t.project $t.topic $t.task)
        {
            project: $t.project
            topic: $t.topic
            task: $t.task
            path: $path
            present: ($path | path exists)
            done: (read-task-meta $t.project $t.topic $t.task).done
        }
    }
}

def orphan-worktrees [] {
    all-tasks
    | where {|t| not ((task-meta-path $t.project $t.topic $t.task) | path exists) }
}

def task-count-summary [tasks: list] {
    let total = ($tasks | length)
    let open = ($tasks | where {|t| not $t.done } | length)
    if $total == 0 { "no tasks" } else if $open == 0 { "all done" } else { $"($open)/($total) open" }
}

def project-completions [] {
    if not ($PROJECTS_BASE | path exists) { return [] }
    try {
        let tasks = (known-tasks)
        ls $PROJECTS_BASE
        | where type == dir
        | get name
        | where { is-git-repo $in }
        | each {|p|
            let name = ($p | path basename)
            let mine = ($tasks | where project == $name)
            let open = ($mine | where {|t| not $t.done } | length)
            {
                value: $name
                description: $"project — (task-count-summary $mine)"
                rank: (if $open > 0 { 0 } else { 1 })
            }
        }
        | sort-by rank value
        | each {|r| { value: $r.value, description: $r.description } }
    } catch { [] }
}

def topic-completions [context?: string] {
    let proj_filter = if $context != null { flag-from-context $context ["--project" "-p"] } else { null }
    let tasks = (known-tasks | where {|t| ($proj_filter == null) or ($t.project == $proj_filter) })

    notes-topic-dirs
    | append ($tasks | each {|t| { project: $t.project, topic: $t.topic } })
    | where {|r| ($proj_filter == null) or ($r.project == $proj_filter) }
    | uniq-by project topic
    | group-by topic
    | items {|topic, rows|
        let projects = ($rows | get project | uniq | sort | str join ", ")
        let mine = ($tasks | where topic == $topic)
        {
            value: $topic
            description: $"($projects) — (task-count-summary $mine)"
            rank: (if (($mine | where {|t| not $t.done } | length) > 0) { 0 } else { 1 })
        }
    }
    | sort-by rank value
    | each {|r| { value: $r.value, description: $r.description } }
}

def task-completion-rows [live_only: bool, context?: string] {
    let proj_filter = if $context != null { flag-from-context $context ["--project" "-p"] } else { null }
    let topic_filter = if $context != null { flag-from-context $context ["--topic" "-t"] } else { null }

    known-tasks
    | where {|t| ($proj_filter == null) or ($t.project == $proj_filter) }
    | where {|t| ($topic_filter == null) or ($t.topic == $topic_filter) }
    | where {|t| (not $live_only) or $t.present }
    | each {|t|
        let tag = $"($t.project)/($t.topic)"
        let suffix = if $t.done { " [done]" } else if not $t.present { " [removed]" } else { "" }
        {
            value: $t.task
            description: $"($tag)($suffix)"
            rank: (if $t.done { 2 } else if not $t.present { 1 } else { 0 })
        }
    }
    | sort-by rank value
    | each {|r| { value: $r.value, description: $r.description } }
}

def task-completions [context?: string] {
    task-completion-rows false $context
}

def live-task-completions [context?: string] {
    task-completion-rows true $context
}

def base-branch-completions [context: string] {
    let proj_name = (flag-from-context $context ["--project" "-p"])

    let proj_path = if $proj_name != null {
        $PROJECTS_BASE | path join $proj_name
    } else {
        let current = (pwd)
        if ($current | str starts-with $"($PROJECTS_BASE)/") {
            $PROJECTS_BASE | path join ($current | str replace $"($PROJECTS_BASE)/" "" | split row "/" | first)
        } else if ($current | str starts-with $"($WORKTREE_BASE)/") {
            let rel = ($current | str replace $"($WORKTREE_BASE)/" "" | split row "/")
            if ($rel | length) >= 1 { $PROJECTS_BASE | path join ($rel | first) } else { null }
        } else {
            null
        }
    }

    if $proj_path == null or not ($proj_path | path exists) { return [] }
    try {
        ^git -C $proj_path branch --format '%(refname:short)' | lines | where { $in | is-not-empty }
    } catch { [] }
}

def all-tasks [] {
    if not ($WORKTREE_BASE | path exists) { return [] }
    try {
        ls $WORKTREE_BASE | where type == dir | get name | each {|project_path|
            let project = ($project_path | path basename)
            try {
                ls $project_path | where type == dir | get name | each {|topic_path|
                    let topic = ($topic_path | path basename)
                    try {
                        ls $topic_path | where type == dir | get name | where { is-git-repo $in } | each {|task_path|
                            { project: $project, topic: $topic, task: ($task_path | path basename), path: $task_path }
                        }
                    } catch { [] }
                } | flatten
            } catch { [] }
        } | flatten
    } catch { [] }
}

def match-task [pool: list, task_name: string, hint: string] {
    if ($pool | is-empty) { return null }

    let exact = ($pool | where task == $task_name)
    let matches = if ($exact | is-not-empty) { $exact } else {
        $pool | where { $in.task | str contains $task_name }
    }

    if ($matches | is-empty) { return null }
    if ($matches | length) == 1 { return ($matches | first) }

    print "Multiple matching tasks:"
    $matches | each {|m| print $"  ($m.project)/($m.topic)/($m.task)" }
    error make { msg: $"Task '($task_name)' is ambiguous — ($hint)" }
}

def find-task [task_name: string, project?: string] {
    let pool = if $project != null { known-tasks | where project == $project } else { known-tasks }
    let found = (match-task $pool $task_name "narrow it with -p <project>, or give the full task name")
    if $found == null { return null }
    if not $found.present {
        error make { msg: $"Task '($found.project)/($found.topic)/($found.task)' is not checked out — run 'hwt restore ($found.task) -p ($found.project)'" }
    }
    $found
}

def find-known-task [task_name: string, project?: string] {
    let pool = if $project != null { known-tasks | where project == $project } else { known-tasks }
    match-task $pool $task_name "narrow it with -p <project>, or give the full task name"
}

def find-task-in-notes [task_name: string, project?: string, topic?: string] {
    let pool = (known-tasks
        | where {|t| ($project == null) or ($t.project == $project) }
        | where {|t| ($topic == null) or ($t.topic == $topic) })
    match-task $pool $task_name "narrow it with -p <project> or -t <topic>, or give the full task name"
}

def notes-task-completions [context?: string] {
    let project = if $context != null { flag-from-context $context ["--project" "-p"] } else { null }
    let topic = if $context != null { flag-from-context $context ["--topic" "-t"] } else { null }

    known-tasks
    | where {|t| ($project == null) or ($t.project == $project) }
    | where {|t| ($topic == null) or ($t.topic == $topic) }
    | each {|t|
        let done = $t.done
        let suffix = if $t.present { (if $done { " [done]" } else { "" }) } else { " [removed]" }
        {
            value: $t.task
            description: $"($t.project)/($t.topic)($suffix)"
            rank: (if not $t.present { 0 } else if $done { 2 } else { 1 })
        }
    }
    | sort-by rank value
    | each {|r| { value: $r.value, description: $r.description } }
}

def find-project [name?: string] {
    if $name != null {
        let project_path = ($PROJECTS_BASE | path join $name)
        if not ($project_path | path exists) {
            error make { msg: $"Project '($name)' not found in ($PROJECTS_BASE)" }
        }
        if not (is-git-repo $project_path) {
            error make { msg: $"Project '($name)' is not a git repository" }
        }
        return { path: $project_path, name: $name }
    }

    let current = (pwd)

    if ($current | str starts-with $"($PROJECTS_BASE)/") {
        let proj_name = ($current | str replace $"($PROJECTS_BASE)/" "" | split row "/" | first)
        let proj_path = ($PROJECTS_BASE | path join $proj_name)
        if not (is-git-repo $proj_path) {
            error make { msg: $"'($proj_name)' is not a git repository. Use -p to select a project." }
        }
        return { path: $proj_path, name: $proj_name }
    }

    if ($current | str starts-with $"($WORKTREE_BASE)/") {
        let parts = ($current | str replace $"($WORKTREE_BASE)/" "" | split row "/")
        if ($parts | length) >= 1 {
            let proj_name = ($parts | first)
            let proj_path = ($PROJECTS_BASE | path join $proj_name)
            if ($proj_path | path exists) and (is-git-repo $proj_path) {
                return { path: $proj_path, name: $proj_name }
            }
        }
    }

    error make { msg: $"Not in a project under ($PROJECTS_BASE) or ($WORKTREE_BASE). Use -p to select one." }
}

def task-from-cwd [] {
    let parts = (task-parts-from-path (pwd))
    if $parts == null { return null }
    let task_path = ($WORKTREE_BASE | path join $parts.project $parts.topic $parts.task)
    if not ($task_path | path exists) { return null }
    { project: $parts.project, topic: $parts.topic, task: $parts.task, path: $task_path }
}

def resolve-task-arg [task?: string, project?: string] {
    if $task != null {
        find-known-task $task $project
    } else {
        let from_cwd = task-from-cwd
        if $from_cwd == null {
            error make { msg: $"No task given and the current directory is not under ($WORKTREE_BASE)/<project>/<topic>/<task>/" }
        }
        $from_cwd
    }
}

def registered-worktrees [main_repo: path] {
    git-out $main_repo ["worktree" "list" "--porcelain"]
    | split row "\n\n"
    | each {|block| $block | lines | where { $in | is-not-empty } }
    | where {|lines| $lines | any { $in | str starts-with "worktree " } }
    | each {|lines|
        {
            path: ($lines | where { $in | str starts-with "worktree " } | first | str substring 9.. | path expand)
            branch: ($lines | where { $in | str starts-with "branch refs/heads/" } | get -o 0 | default "" | str substring 18..)
            prunable: ($lines | any { $in | str starts-with "prunable" })
        }
    }
}

def prune-dead-worktrees [main_repo: path] {
    let stale = (registered-worktrees $main_repo | where prunable)
    if ($stale | is-empty) { return }
    for w in $stale { print $"Clearing stale worktree registration: ($w.path)" }
    ^git -C $main_repo worktree prune
}

def branch-checked-out-at [main_repo: path, branch: string] {
    let hits = (registered-worktrees $main_repo | where branch == $branch)
    if ($hits | is-empty) { null } else { ($hits | first).path }
}

def remote-branch-ref [main_repo: path, branch: string] {
    git-out $main_repo ["remote"]
    | lines
    | where { $in | is-not-empty }
    | each {|r| $"refs/remotes/($r)/($branch)" }
    | where {|r| ref-exists $main_repo $r }
    | get -o 0
}

def create-worktree [main_repo: path, worktree_dir: path, task: string, base?: string] {
    prune-dead-worktrees $main_repo

    if ($worktree_dir | path exists) {
        let target = ($worktree_dir | path expand)
        if (registered-worktrees $main_repo | any {|w| $w.path == $target }) {
            print $"Worktree already present: ($worktree_dir)"
            return
        }
        if (ls -a $worktree_dir | is-empty) {
            rm $worktree_dir
        } else {
            error make { msg: $"($worktree_dir) exists and is not a registered worktree — move it aside, then retry" }
        }
    }

    let has_local = (ref-exists $main_repo $"refs/heads/($task)")
    let add_args = if $has_local {
        let at = (branch-checked-out-at $main_repo $task)
        if $at != null {
            error make { msg: $"Branch '($task)' is already checked out at ($at)" }
        }
        print $"Creating worktree for existing branch '($task)'..."
        ["worktree" "add" ($worktree_dir | into string) $task]
    } else {
        let remote_ref = (remote-branch-ref $main_repo $task)
        let base_ref = if $base != null { $base } else if $remote_ref != null { $remote_ref } else { "HEAD" }
        print $"Creating worktree with new branch '($task)' from ($base_ref)..."
        ["worktree" "add" "-b" $task ($worktree_dir | into string) $base_ref]
    }

    let r = (do -i { ^git -C $main_repo ...$add_args } | complete)
    let out = ([$r.stdout, $r.stderr] | str join | str trim)
    if $r.exit_code != 0 {
        error make { msg: $"git ($add_args | str join ' ') failed: ($out)" }
    }
    if ($out | is-not-empty) { print $out }
}

# Create a new worktree for a task
export def --env "hwt new" [
    task: string@task-completions                # Task/branch name
    --project (-p): string@project-completions   # Project (defaults to the current repo)
    --topic (-t): string@topic-completions       # Topic to group under (required for new tasks)
    --base (-b): string@base-branch-completions  # Base branch (defaults to current HEAD)
    --no-cd                                      # Don't cd to the new worktree
] {
    ensure-worktree-dir

    let proj = find-project $project

    let resolved_topic = if $topic != null {
        $topic
    } else {
        let found = find-known-task $task $proj.name
        if $found != null {
            $found.topic
        } else {
            error make { msg: "Topic is required for new tasks. Use --topic (-t)." }
        }
    }

    let worktree_dir = ($WORKTREE_BASE | path join $proj.name $resolved_topic $task)

    if ($worktree_dir | path exists) {
        ensure-notes-dir $proj.name $resolved_topic $task | ignore
        if not ((task-meta-path $proj.name $resolved_topic $task) | path exists) {
            write-task-meta $proj.name $resolved_topic $task { done: false, blocked: null }
            print $"Recorded task.json for existing worktree: ($proj.name)/($resolved_topic)/($task)"
        }
        if $no_cd {
            print $"Worktree already exists: ($worktree_dir)"
        } else {
            cd $worktree_dir
            print $"Switched to existing worktree: ($worktree_dir)"
        }
        return $worktree_dir
    }

    let topic_dir = ($WORKTREE_BASE | path join $proj.name $resolved_topic)
    if not ($topic_dir | path exists) { mkdir $topic_dir }

    create-worktree $proj.path $worktree_dir $task $base

    print $"Created worktree: ($worktree_dir)"
    ensure-notes-dir $proj.name $resolved_topic $task | ignore
    write-task-meta $proj.name $resolved_topic $task { done: false, blocked: null }

    if not $no_cd { cd $worktree_dir }
    $worktree_dir
}

def aspect-parent [task?: string, project?: string] {
    if $task != null {
        let found = (find-known-task $task $project)
        if $found == null { error make { msg: $"Task '($task)' not found" } }
        return $found
    }
    let of_aspect = (hcdev-aspect-of-path (pwd))
    if $of_aspect != null {
        return {
            project: $of_aspect.project
            topic: $of_aspect.topic
            task: $of_aspect.task
            path: ($WORKTREE_BASE | path join $of_aspect.project $of_aspect.topic $of_aspect.task)
        }
    }
    let from_cwd = task-from-cwd
    if $from_cwd == null {
        error make { msg: $"No --task given and the current directory is not a task or aspect worktree" }
    }
    $from_cwd
}

def aspect-meta-path [parent: record, name: string] {
    hcdev-aspect-notes $parent.project $parent.topic $parent.task $name | path join "aspect.json"
}

def aspect-completions [context?: string] {
    let parent = (try { aspect-parent } catch { null })
    if $parent == null { return [] }
    let dir = ($NOTES_BASE | path join $parent.project $parent.topic $parent.task "aspects")
    try { ls $dir | where type == dir | get name | path basename } catch { [] }
}

def rebase-aspect-checkout [dir: path, main_repo: path, base?: string] {
    let dirty = (^git -C $dir status --porcelain | str trim)
    if $dirty != "" {
        error make { msg: $"($dir) has uncommitted changes; commit or drop them before rebasing it onto its base" }
    }
    let start_ref = (aspect-start-ref $main_repo $base)
    let r = (do -i { ^git -C $dir rebase $start_ref } | complete)
    if $r.exit_code != 0 {
        do -i { ^git -C $dir rebase --abort } | complete | ignore
        error make { msg: $"Rebasing ($dir) onto ($start_ref) conflicted and was aborted; the branch is unchanged. ($r.stderr | str trim)" }
    }
    print $"Rebased ($dir | path basename) onto ($start_ref)"
}

def aspect-start-ref [main_repo: path, base?: string] {
    if $base == null { return (default-base-ref $main_repo) }
    do -i { ^git -C $main_repo fetch -q origin } | complete | ignore
    if (ref-exists $main_repo $"refs/remotes/origin/($base)") { return $"origin/($base)" }
    if (ref-exists $main_repo $"refs/heads/($base)") { return $base }
    error make { msg: $"Base branch '($base)' exists neither on origin nor locally in ($main_repo)" }
}

def task-aspects [t: record] {
    let dir = ($NOTES_BASE | path join $t.project $t.topic $t.task "aspects")
    if not ($dir | path exists) { return [] }
    ls $dir | where type == dir | get name | path basename | each {|name|
        let meta = (try { open --raw ($dir | path join $name "aspect.json") | from json } catch { {} })
        let wt = (hcdev-aspect-worktree $t.project $t.topic $t.task $name)
        { name: $name, state: ($meta.state? | default "open"), base: ($meta.base? | default null), pr: ($meta.pr? | default null), dir: $wt, present: ($wt | path exists) }
    }
}

def remove-aspect-worktrees [t: record, force: bool] {
    let main_repo = ($PROJECTS_BASE | path join $t.project)
    for a in (task-aspects $t | where present) {
        let args = if $force { ["worktree" "remove" "--force" $a.dir] } else { ["worktree" "remove" $a.dir] }
        let r = (do -i { ^git -C $main_repo ...$args } | complete)
        if $r.exit_code != 0 {
            error make { msg: $"Aspect ($a.name) of ($t.task) could not be removed, so ($t.task) was left in place: ($r.stderr | str trim) — commit or drop its changes, or pass -f" }
        }
        print $"  removed aspect worktree: ($a.name)"
        remove-empty-dirs-up ($a.dir | path dirname) ($a.dir | path dirname | path dirname | path dirname | path dirname)
    }
}

def restore-aspect-worktrees [t: record] {
    let main_repo = ($PROJECTS_BASE | path join $t.project)
    let started = {|a| $a.state != "open" or (ref-exists $main_repo $"refs/heads/($t.task)@($a.name)") }
    for a in (task-aspects $t | where {|a| (not $a.present) and $a.state != "closed" and (do $started $a) }) {
        mkdir ($a.dir | path dirname)
        create-worktree $main_repo $a.dir $"($t.task)@($a.name)" (aspect-start-ref $main_repo $a.base)
        print $"  restored aspect worktree: ($a.name)"
    }
}

def remove-empty-dirs-up [dir: path, stop: path] {
    mut d = ($dir | path expand)
    let stop_at = ($stop | path expand)
    while ($d != $stop_at) and ($d | str starts-with $"($stop_at)/") and ($d | path exists) and ((ls -a $d | length) == 0) {
        rm $d
        $d = ($d | path dirname)
    }
}

def default-base-ref [repo: path] {
    do -i { ^git -C $repo fetch -q origin } | complete | ignore
    let remote = (["main" "master"] | where {|c| ref-exists $repo $"refs/remotes/origin/($c)" } | get -o 0)
    if $remote != null { return $"origin/($remote)" }
    let local = (["main" "master"] | where {|c| ref-exists $repo $"refs/heads/($c)" } | get -o 0)
    if $local != null { return $local }
    error make { msg: $"($repo) has neither main nor master" }
}

# Add aspect `name` to a task: a part of the task, recorded as a notes dir
# holding `aspect.json` (its kind, state `open`, goal, base) and a `brief.md`
# seeded from `--goal` when none exists. Nothing is checked out and nothing is
# opened — `hwt aspect start` does both, now or later in the task. `--base`
# names the branch the aspect is cut from and its PR targets; without it, the
# repo's default branch. `--after` names the aspects of the same task this one
# follows, comma-separated: it is recorded as `after`, for the aspect's own
# session to wait on, and replaces an earlier list. The task is the current directory's — a task or aspect
# worktree — unless `--task` names it. Idempotent: an existing aspect keeps its
# notes and its kind, and a closed one goes back to `open`. Returns the aspect's
# notes dir. Errors on a name that is not a lowercase slug, a kind other than
# `research` or `code`, an `--after` naming itself or no aspect of the task, or
# an unknown task.
export def "hwt aspect new" [
    name: string                                 # Aspect name, a lowercase slug
    --goal (-g): string                          # The question or goal, seeds brief.md
    --kind (-k): string = "research"             # research (answer into findings.md) or code (merged PR)
    --base (-b): string                          # Branch to cut from and target (default: the default branch)
    --after (-a): string                         # Aspects this one follows, comma-separated
    --task: string@task-completions              # Parent task (defaults to the current directory's)
    --project (-p): string@project-completions   # Disambiguate the task across projects
] {
    if not ($name =~ '^[a-z0-9][a-z0-9_-]*$') {
        error make { msg: $"Aspect name '($name)' must be a lowercase slug: a-z, 0-9, '-' and '_'" }
    }
    if $name == "main" {
        error make { msg: "Aspect name 'main' is taken: it is the mail name of the task's own session" }
    }
    if $kind not-in ["research" "code"] {
        error make { msg: $"Aspect kind '($kind)' is neither research nor code" }
    }
    let parent = (aspect-parent $task $project)
    let follows = ($after | default "" | split row "," | str trim | where {|a| $a != "" })
    for a in $follows {
        if $a == $name {
            error make { msg: $"Aspect ($name) cannot follow itself" }
        }
        if not (aspect-meta-path $parent $a | path exists) {
            error make { msg: $"Task ($parent.task) has no aspect '($a)' for ($name) to follow" }
        }
    }
    let notes = (hcdev-aspect-notes $parent.project $parent.topic $parent.task $name)
    mkdir $notes
    let meta_file = ($notes | path join "aspect.json")
    let today = (date now | format date "%Y-%m-%d")
    if ($meta_file | path exists) {
        let meta = (open --raw $meta_file | from json)
        if ($meta.state? == "closed") {
            $meta | upsert state "open" | to json --indent 2 | save -f $meta_file
            print $"Reopened aspect ($name)"
        }
        if $after != null {
            open --raw $meta_file | from json | upsert after $follows | to json --indent 2 | save -f $meta_file
        }
    } else {
        {
            kind: $kind
            state: "open"
            goal: ($goal | default "")
            base: $base
            after: $follows
            branch: $"($parent.task)@($name)"
            created: $today
        } | to json --indent 2 | save -f $meta_file
    }
    let brief = ($notes | path join "brief.md")
    if not ($brief | path exists) {
        $"---
title: \"($parent.task) — Aspect: ($name)\"
created: ($today)
tags:
  - aspect
  - ($kind)
---

## Goal

($goal | default '{to be written}')
" | save -f $brief
    }
    let recorded = (open --raw $meta_file | from json | get -o kind | default $kind)
    print $"Aspect ($parent.task)/($name) \(($recorded)\): ($notes)"
    print $"  start: hwt aspect start ($name)"
    $notes
}

# Start aspect `name` of a task: fetch, then check out branch `<task>@<name>` at
# `~/fun_aspects/<project>/<topic>/<task>/<name>` — cut from the current tip of
# the aspect's base, or, when the branch already exists, rebased onto it — and
# open it as a tab of the task's session (`hcdev tab`), unless `--no-tab`. The
# state stays `open` until the tab's Claude picks the aspect up. An aspect
# already checked out is not rebased again, only opened — unless `--rebase`,
# which fetches and rebases it onto its base's current tip first, refusing a
# dirty worktree. Returns the worktree path. Errors when the task has no such aspect, when the aspect is closed
# (`hwt aspect new <name>` reopens it), when the project's main checkout or the
# named base branch is missing, and when the rebase conflicts — it is aborted,
# leaving the branch as it was.
export def "hwt aspect start" [
    name: string@aspect-completions              # Aspect name
    --no-tab                                     # Check it out but open no tab
    --rebase                                     # Rebase an existing checkout onto the base's current tip
    --task: string@task-completions              # Parent task (defaults to the current directory's)
    --project (-p): string@project-completions   # Disambiguate the task across projects
] {
    let parent = (aspect-parent $task $project)
    let meta_file = (aspect-meta-path $parent $name)
    if not ($meta_file | path exists) {
        error make { msg: $"Task ($parent.task) has no aspect '($name)' — 'hwt aspect new ($name)' adds one" }
    }
    let meta = (open --raw $meta_file | from json)
    if ($meta.state? == "closed") {
        error make { msg: $"Aspect ($name) is closed — 'hwt aspect new ($name)' reopens it" }
    }
    let main_repo = ($PROJECTS_BASE | path join $parent.project)
    if not ($main_repo | path exists) {
        error make { msg: $"Main repo not found at ($main_repo)" }
    }
    let dir = (hcdev-aspect-worktree $parent.project $parent.topic $parent.task $name)
    if not ($dir | path exists) {
        let branch = $"($parent.task)@($name)"
        let start_ref = (aspect-start-ref $main_repo ($meta.base? | default null))
        let existed = (ref-exists $main_repo $"refs/heads/($branch)")
        mkdir ($dir | path dirname)
        create-worktree $main_repo $dir $branch $start_ref
        if $existed {
            let r = (do -i { ^git -C $dir rebase $start_ref } | complete)
            if $r.exit_code != 0 {
                do -i { ^git -C $dir rebase --abort } | complete | ignore
                error make { msg: $"Rebasing ($branch) onto ($start_ref) conflicted and was aborted; the branch is unchanged at ($dir). ($r.stderr | str trim)" }
            }
            print $"Rebased ($branch) onto ($start_ref)"
        }
    } else if $rebase {
        rebase-aspect-checkout $dir $main_repo ($meta.base? | default null)
    }
    if not $no_tab {
        hcdev tab $name --task $parent.task --project $parent.project
    }
    $dir
}

# The aspects of a task, as [{name, kind, state, goal, base, after, created,
# present}] — `present` is whether its worktree is checked out. The task is the
# current directory's unless `--task` names it. An unreadable `aspect.json`
# lists with state `unreadable` rather than being skipped.
export def "hwt aspect list" [
    --task: string@task-completions              # Parent task (defaults to the current directory's)
    --project (-p): string@project-completions   # Disambiguate the task across projects
] {
    let parent = (aspect-parent $task $project)
    let dir = ($NOTES_BASE | path join $parent.project $parent.topic $parent.task "aspects")
    if not ($dir | path exists) { return [] }
    ls $dir | where type == dir | get name | path basename | sort | each {|name|
        let meta = (try { open --raw (aspect-meta-path $parent $name) | from json } catch { {state: "unreadable"} })
        let state = ($meta.state? | default "open")
        let pr = ($meta.pr? | default null)
        {
            name: $name
            kind: ($meta.kind? | default "research")
            state: $state
            goal: ($meta.goal? | default "")
            base: ($meta.base? | default null)
            after: ($meta.after? | default [])
            created: ($meta.created? | default "")
            present: ((hcdev-aspect-worktree $parent.project $parent.topic $parent.task $name) | path exists)
            outcome: ($meta.outcome? | default "")
            open_items: ($meta.open_items? | default [])
            pr: $pr
            pr_state: (if $state == "pr" and $pr != null { pr-state $pr } else { null })
        }
    }
}

# Close aspect `name`: remove its worktree and set its state to
# `closed`. The notes and the `<task>@<name>` branch are kept, so `hwt aspect
# new <name>` brings it back. Refuses a dirty worktree unless `--force`, as
# `git worktree remove` does. Errors when the task has no such aspect.
export def "hwt aspect close" [
    name: string@aspect-completions              # Aspect name
    --task: string@task-completions              # Parent task (defaults to the current directory's)
    --project (-p): string@project-completions   # Disambiguate the task across projects
    --force (-f)                                 # Remove even if the worktree is dirty
] {
    let parent = (aspect-parent $task $project)
    let meta_file = (aspect-meta-path $parent $name)
    if not ($meta_file | path exists) {
        error make { msg: $"Task ($parent.task) has no aspect '($name)'" }
    }
    let dir = (hcdev-aspect-worktree $parent.project $parent.topic $parent.task $name)
    if ($dir | path exists) {
        let main_repo = ($PROJECTS_BASE | path join $parent.project)
        let args = if $force { ["worktree" "remove" "--force" $dir] } else { ["worktree" "remove" $dir] }
        let r = (do -i { ^git -C $main_repo ...$args } | complete)
        if $r.exit_code != 0 {
            error make { msg: $"git ($args | str join ' ') failed: ($r.stderr | str trim)" }
        }
        remove-empty-dirs-up ($dir | path dirname) ($dir | path dirname | path dirname | path dirname | path dirname)
    }
    open --raw $meta_file | from json | upsert state "closed" | to json --indent 2 | save -f $meta_file
    print $"Closed aspect ($parent.task)/($name); notes kept"
}

def default-branch-name [repo: path] {
    let remote = (["main" "master"] | where {|c| ref-exists $repo $"refs/remotes/origin/($c)" } | get -o 0)
    if $remote != null { return $remote }
    ["main" "master"] | where {|c| ref-exists $repo $"refs/heads/($c)" } | get -o 0
}

# The aspect the current directory belongs to, as {project, topic, task, name,
# kind, state, base, after, worktree, record, task_notes, brief}. In a task
# worktree it is the task's own, unnamed aspect: `name` and `state` are null,
# `kind` is `code`, and `record` is the task's notes dir, where its `brief` is
# `issue.md`. In an aspect worktree `record` is the aspect's notes dir and
# `brief` its `brief.md`. `record` is where the aspect's `build-task.json` and
# the files its stages write live. `brief` is null when the file does not
# exist, and `base` — the branch the work is cut from and its PR targets — is
# null when the project's main checkout has neither `main` nor `master`.
# Errors outside a task or aspect worktree.
export def "hwt aspect here" [] {
    let of_aspect = (hcdev-aspect-of-path (pwd))
    let parent = (aspect-parent)
    let task_notes = ($NOTES_BASE | path join $parent.project $parent.topic $parent.task)
    let main_repo = ($PROJECTS_BASE | path join $parent.project)
    let named = ($of_aspect != null)
    let record = if $named { hcdev-aspect-notes $parent.project $parent.topic $parent.task $of_aspect.name } else { $task_notes }
    let meta = if $named { try { open --raw ($record | path join "aspect.json") | from json } catch { {} } } else { {} }
    let brief = ($record | path join (if $named { "brief.md" } else { "issue.md" }))
    {
        project: $parent.project
        topic: $parent.topic
        task: $parent.task
        name: (if $named { $of_aspect.name } else { null })
        kind: (if $named { $meta.kind? | default "research" } else { "code" })
        state: (if $named { $meta.state? | default "open" } else { null })
        base: ($meta.base? | default (default-branch-name $main_repo))
        after: ($meta.after? | default [])
        worktree: (if $named { hcdev-aspect-worktree $parent.project $parent.topic $parent.task $of_aspect.name } else { $parent.path })
        record: $record
        task_notes: $task_notes
        brief: (if ($brief | path exists) { $brief } else { null })
    }
}

# Move the current directory's aspect to stage `phase`: writes `phase`,
# `waiting_on` and `written` into the `build-task.json` of its record dir,
# creating the file when it is missing and keeping every other key.
# `phase_since` moves only when `phase` changes. Without `--waiting-on`,
# `waiting_on` is cleared. Errors outside a task or aspect worktree.
export def "hwt aspect stage" [
    phase: string                # The stage the aspect is in from now on
    --waiting-on (-w): string    # What the aspect waits for me to decide or do
] {
    let here = (hwt aspect here)
    mkdir $here.record
    let file = ($here.record | path join "build-task.json")
    let old = (try { open --raw $file | from json } catch { {} })
    let now = (date now | format date "%+")
    let since = if ($old.phase? == $phase) and ($old.phase_since? != null) { $old.phase_since } else { $now }
    $old
    | upsert phase $phase
    | upsert phase_since $since
    | upsert waiting_on $waiting_on
    | upsert written $now
    | to json --indent 2
    | save -f $file
    print $"($here.task)(if $here.name != null { $'/($here.name)' } else { '' }): ($phase)(if $waiting_on != null { $' — waiting on ($waiting_on)' } else { '' })"
}

def pr-owning-tasks [url: string] {
    if not ($NOTES_BASE | path exists) { return [] }
    let target = ($url | str replace -r '\.git$' '' | str replace -r '/+$' '')
    try {
        glob $"($NOTES_BASE)/*/*/*/prs.json"
        | each {|f|
            let entries = (try { open $f } catch { [] })
            let urls = (try { $entries | get url } catch { [] })
            let hit = ($urls | any {|u|
                ($u | str replace -r '\.git$' '' | str replace -r '/+$' '') == $target
            })
            if $hit {
                let task_dir = ($f | path dirname)
                let rel = ($task_dir | path relative-to $NOTES_BASE | path split)
                { project: ($rel | get 0), topic: ($rel | get 1), task: ($rel | get 2), notes_path: $task_dir }
            }
        }
        | compact
    } catch { [] }
}

# Create a worktree from a GitHub PR URL.
# Looks the PR up via `gh`, finds the matching project under ~/fun_repos/, fetches
# the head branch, and creates a worktree in the standard layout. Without --topic,
# the URL is reverse-looked-up in the notes prs.json files so the worktree lands
# beside existing notes.
export def --env "hwt pr" [
    url: string                              # PR URL (https://github.com/owner/repo/pull/123)
    --topic (-t): string@topic-completions   # Topic (only needed when no notes track this PR)
    --no-cd                                  # Don't cd to the new worktree
] {
    ensure-worktree-dir

    let url_match = ($url | parse --regex 'github\.com[/:](?<owner>[^/]+)/(?<repo>[^/]+?)(?:\.git)?/pull/\d+')
    if ($url_match | is-empty) {
        error make { msg: $"Could not parse PR URL '($url)'. Expected https://github.com/<owner>/<repo>/pull/<n>." }
    }
    let owner = ($url_match | first | get owner)
    let repo_name = ($url_match | first | get repo)

    let info = try {
        ^gh pr view $url --json number,headRefName,isCrossRepository,title | from json
    } catch {
        error make { msg: $"Failed to fetch PR info for '($url)'. Is `gh` installed and authenticated?" }
    }

    let pr_number = $info.number
    let branch = $info.headRefName
    let is_fork = $info.isCrossRepository
    let pr_title = $info.title

    let proj_path = ($PROJECTS_BASE | path join $repo_name)
    if not ($proj_path | path exists) {
        error make { msg: $"Project '($repo_name)' not found in ($PROJECTS_BASE)" }
    }
    if not (is-git-repo $proj_path) {
        error make { msg: $"'($repo_name)' is not a git repository" }
    }

    let sanitized_task = ($branch | str replace -a "/" "-")

    let owners = (pr-owning-tasks $url)
    let resolved = if $topic != null {
        { topic: $topic, task: $sanitized_task }
    } else if ($owners | length) == 1 {
        let o = ($owners | first)
        print $"Found existing notes for this PR: ($o.project)/($o.topic)/($o.task)"
        { topic: $o.topic, task: $o.task }
    } else if ($owners | length) > 1 {
        print "This PR is referenced by multiple notes tasks:"
        $owners | each {|o| print $"  ($o.project)/($o.topic)/($o.task)" }
        error make { msg: "Ambiguous: pass --topic (-t) to choose where the worktree lands." }
    } else {
        let found = find-known-task $sanitized_task $repo_name
        if $found != null {
            { topic: $found.topic, task: $found.task }
        } else {
            error make { msg: "No notes or worktree track this PR. Pass --topic (-t) to create a new task." }
        }
    }

    let worktree_dir = ($WORKTREE_BASE | path join $repo_name $resolved.topic $resolved.task)

    if ($worktree_dir | path exists) {
        if not $no_cd { cd $worktree_dir }
        print $"Worktree already exists: ($worktree_dir)"
        return $worktree_dir
    }

    let topic_dir = ($WORKTREE_BASE | path join $repo_name $resolved.topic)
    if not ($topic_dir | path exists) { mkdir $topic_dir }

    if $is_fork {
        let local_branch = $"pr-($pr_number)-($resolved.task)"
        print $"Fetching cross-repo PR #($pr_number) into local branch '($local_branch)'..."
        ^git -C $proj_path fetch origin $"pull/($pr_number)/head:($local_branch)"
        ^git -C $proj_path worktree add $worktree_dir $local_branch
    } else {
        print $"Fetching branch '($branch)' from origin..."
        ^git -C $proj_path fetch origin $branch
        let branch_exists_local = (do -i { ^git -C $proj_path rev-parse --verify $branch } | complete).exit_code == 0
        if $branch_exists_local {
            ^git -C $proj_path worktree add $worktree_dir $branch
        } else {
            ^git -C $proj_path worktree add -b $branch $worktree_dir $"origin/($branch)"
        }
    }

    print $"Created worktree: ($worktree_dir)"

    let notes_dir = (ensure-notes-dir $repo_name $resolved.topic $resolved.task)
    let prs_file = ($notes_dir | path join "prs.json")
    let existing = if ($prs_file | path exists) { (try { open $prs_file } catch { [] }) } else { [] }
    if not ($existing | any {|e| (try { $e.url } catch { "" }) == $url }) {
        let entry = {
            url: $url
            repo: $"($owner)/($repo_name)"
            title: $pr_title
            opened: (date now | format date "%Y-%m-%d")
        }
        ($existing | append $entry) | save -f $prs_file
        print $"Seeded notes: ($prs_file)"
    } else {
        print $"Notes: ($notes_dir)"
    }

    if $is_fork {
        print "NOTE: fork PR — you cannot push back to pull/N/head."
        print "  To take over, push to your own branch and open a PR."
    } else {
        print $"Take-over ready: commits on '($branch)' push straight to origin/($branch)."
    }

    if not $no_cd { cd $worktree_dir }
    $worktree_dir
}

# List all worktrees
export def "hwt list" [
    --project (-p): string@project-completions  # Filter by project
    --topic (-t): string@topic-completions      # Filter by topic
    --task: string@task-completions             # Filter by task name
] {
    ensure-worktree-dir

    known-tasks
    | where {|t| ($project == null) or ($t.project == $project) }
    | where {|t| ($topic == null) or ($t.topic == $topic) }
    | where {|t| ($task == null) or ($t.task == $task) }
    | each {|t|
        let info = if not $t.present {
            { head: null, branch: null }
        } else {
            try {
                {
                    head: (^git -C $t.path rev-parse --short HEAD | str trim)
                    branch: (try { ^git -C $t.path symbolic-ref --short HEAD | str trim } catch { "(detached)" })
                }
            } catch {
                { head: "???", branch: "???" }
            }
        }
        let block = (task-block-info $t.path)
        {
            project: $t.project
            topic: $t.topic
            task: $t.task
            present: $t.present
            branch: $info.branch
            head: $info.head
            done: $t.done
            blocked: ($block != null)
            ready: (if $block == null { false } else { $block.ready })
            until: (if $block == null { null } else { $block.until })
            path: $t.path
        }
    }
}

# Go to a worktree directory
export def --env "hwt go" [
    task: string@live-task-completions           # Task name
    --project (-p): string@project-completions   # Disambiguate when the name repeats across projects
] {
    let found = find-task $task $project
    if $found == null {
        error make { msg: $"Task '($task)' not found" }
    }
    cd $found.path
}

def remove-task-worktree [found: record, force: bool] {
    let main_repo = ($PROJECTS_BASE | path join $found.project)
    print $"Removing worktree: ($found.project)/($found.topic)/($found.task)"
    remove-aspect-worktrees $found $force

    if ($main_repo | path exists) {
        if $force {
            ^git -C $main_repo worktree remove --force $found.path
        } else {
            ^git -C $main_repo worktree remove $found.path
        }
    } else {
        print "  Warning: main repo not found, removing directory directly"
        rm -rf $found.path
    }

    let topic_path = ($WORKTREE_BASE | path join $found.project $found.topic)
    if ($topic_path | path exists) and ((ls $topic_path | length) == 0) {
        rm -r $topic_path
        print $"Removed empty topic directory: ($found.topic)"
    }
    let project_path = ($WORKTREE_BASE | path join $found.project)
    if ($project_path | path exists) and ((ls $project_path | length) == 0) {
        rm -r $project_path
        print $"Removed empty project directory: ($found.project)"
    }
}

# Remove a task's worktree, and its aspects' worktrees first. The branch, the
# notes, task.json and each aspect's state stay, so `hwt restore` re-creates the
# checkouts; `hwt forget` purges the metadata. A dirty aspect worktree stops the
# removal before the task's own is touched, unless `--force`.
export def "hwt rm" [
    task: string@live-task-completions           # Task to remove
    --project (-p): string@project-completions   # Disambiguate across projects
    --force (-f)                                 # Force removal even if dirty
] {
    let found = find-task $task $project
    if $found == null {
        error make { msg: $"Task '($task)' not found" }
    }

    remove-task-worktree $found $force
    print $"Kept notes. 'hwt restore ($found.task) -p ($found.project)' re-creates it; 'hwt forget ($found.task) -p ($found.project)' purges the metadata."
}

# Remove the worktree, and the aspect worktrees, of every task marked done; the
# branches and the notes stay, so `hwt restore` brings one back. Unattached
# zellij sessions are closed first with `zclean`, across all sessions. A task is
# left in place, with a warning, while any of its checkouts has uncommitted
# changes or commits no remote has, while its hcdev session is still running,
# or while the caller is inside it. `--dry-run` reports without closing or
# removing anything.
export def "hwt sweep" [
    --dry-run (-n)   # Show what would be removed and kept
] {
    if not $dry_run { zclean }
    let here = ($env.PWD | path expand)
    let done = (known-tasks | where done and present)
    if ($done | is-empty) {
        print "No done task is checked out"
        return
    }
    mut removed = []
    mut kept = []
    for t in $done {
        let reasons = (sweep-blockers $t $here)
        let name = $"($t.project)/($t.topic)/($t.task)"
        if ($reasons | is-not-empty) {
            $kept = ($kept | append { task: $name, reasons: $reasons })
        } else if $dry_run {
            $removed = ($removed | append $name)
        } else {
            let r = (try { remove-task-worktree $t false; null } catch {|e| $e.msg })
            if $r == null {
                $removed = ($removed | append $name)
            } else {
                $kept = ($kept | append { task: $name, reasons: [$r] })
            }
        }
    }
    let verb = if $dry_run { "Would remove" } else { "Removed" }
    print ""
    print $"($verb) ($removed | length) done worktree\(s\)"
    for n in $removed { print $"  ($n)" }
    if ($kept | is-not-empty) {
        print $"Warning: kept ($kept | length) done worktree\(s\):"
        for k in $kept { print $"  ($k.task) — ($k.reasons | str join '; ')" }
    }
}

def sweep-blockers [t: record, here: string] {
    let checkouts = ([{ label: "worktree", dir: $t.path }]
        | append (task-aspects $t | where present | each {|a| { label: $"aspect ($a.name)", dir: $a.dir } }))
    let inside = if ($checkouts | any {|c| $here == ($c.dir | path expand) or ($here | str starts-with $"($c.dir | path expand)/") }) {
        ["you are inside it"]
    } else { [] }
    let session = if (hcdev-session-live (hcdev-session-name $t.project $t.topic $t.task)) {
        ["its hcdev session is attached"]
    } else { [] }
    let dirty = ($checkouts | each {|c|
        let status = (do -i { ^git -C $c.dir status --porcelain } | complete)
        let unpushed = (do -i { ^git -C $c.dir log --oneline HEAD --not --remotes } | complete)
        [
            (if $status.exit_code != 0 { $"($c.label): git status failed" } else if ($status.stdout | str trim | is-not-empty) { $"($c.label) has uncommitted changes" })
            (if $unpushed.exit_code == 0 and ($unpushed.stdout | str trim | is-not-empty) { $"($c.label) has ($unpushed.stdout | str trim | lines | length) commit\(s\) no remote has" })
        ] | compact
    } | flatten)
    $inside | append $session | append $dirty
}

# Re-create a removed task's worktree from its notes directory, and the worktree
# of each of its aspects that was started, is not closed and is not checked out. The
# branch is the task name — an existing local branch is reused, else the
# branch's own remote-tracking ref, else HEAD; an aspect's is `<task>@<name>`,
# else cut from its base.
# Only the notes path is needed, so a task whose task.json was purged by `hwt
# forget` still restores. A task already present still gets its missing
# aspects back.
#
# Repairs a checkout left half-removed as far as it can: a stale registration or
# an empty directory at the task path is cleared rather than reported. A directory
# with contents that is not a worktree, and a branch checked out elsewhere, raise.
export def --env "hwt restore" [
    task: string@notes-task-completions   # Task to restore (from the notes tree)
    --project (-p): string@project-completions  # Disambiguate across projects
    --topic (-t): string@topic-completions      # Disambiguate across topics
    --no-cd                               # Don't cd into the restored worktree
] {
    let found = find-task-in-notes $task $project $topic
    if $found == null {
        error make { msg: $"No notes directory found for '($task)' under ($NOTES_BASE)" }
    }
    if $found.present and (is-git-repo $found.path) {
        print $"Already present: ($found.path)"
        restore-aspect-worktrees $found
        if not $no_cd { cd $found.path }
        return $found.path
    }

    let main_repo = ($PROJECTS_BASE | path join $found.project)
    if not ($main_repo | path exists) {
        error make { msg: $"Main repo not found at ($main_repo)" }
    }

    ensure-worktree-dir
    let topic_dir = ($WORKTREE_BASE | path join $found.project $found.topic)
    if not ($topic_dir | path exists) { mkdir $topic_dir }

    create-worktree $main_repo $found.path $found.task
    print $"Restored: ($found.project)/($found.topic)/($found.task)"
    restore-aspect-worktrees $found

    if not $no_cd { cd $found.path }
    $found.path
}

# Purge a task's metadata so it drops out of the overview. Removes task.json only
# (journals and prs.json stay). With --all, removes the whole notes task dir.
export def "hwt forget" [
    task: string@notes-task-completions   # Task to forget
    --project (-p): string@project-completions  # Disambiguate across projects
    --topic (-t): string@topic-completions      # Disambiguate across topics
    --all (-a)                            # Also delete the notes task directory
] {
    let found = find-task-in-notes $task $project $topic
    if $found == null {
        error make { msg: $"No notes directory found for '($task)' under ($NOTES_BASE)" }
    }
    if $found.present {
        print $"Warning: worktree still exists at ($found.path). Run 'hwt rm ($found.task) -p ($found.project)' first if you meant to remove it."
    }
    let notes_dir = ($NOTES_BASE | path join $found.project $found.topic $found.task)
    if $all {
        if ($notes_dir | path exists) { rm -r $notes_dir }
        let topic_dir = ($NOTES_BASE | path join $found.project $found.topic)
        if ($topic_dir | path exists) and ((ls $topic_dir | length) == 0) { rm -r $topic_dir }
        let project_dir = ($NOTES_BASE | path join $found.project)
        if ($project_dir | path exists) and ((ls $project_dir | length) == 0) { rm -r $project_dir }
        print $"Forgot ($found.project)/($found.topic)/($found.task) — removed notes dir"
    } else {
        let meta = (task-meta-path $found.project $found.topic $found.task)
        if ($meta | path exists) { rm $meta }
        print $"Forgot ($found.project)/($found.topic)/($found.task) — removed task.json"
    }
}

# Mark a task done (defaults to the task containing the current directory).
# Refuses while any of its aspects is unfinished — not `reported`, `done` or
# `closed` — and unless its pull requests, those in `prs.json` and its aspects'
# `pr`, have settled: none still open, at least one merged. A task with no pull
# request at all passes when it has aspects and every one is finished. Their
# state is read live from `gh`, so a state it cannot read refuses too. `--force` skips both
# checks. `--dropped` records that the task will not be done, skips both checks,
# and writes `"dropped": true` beside `"done": true`.
export def "hwt done" [
    task?: string@task-completions                # Task (defaults to cwd's task)
    --project (-p): string@project-completions    # Disambiguate across projects
    --force (-f)                                  # Mark it done with aspects unfinished or PRs unmerged
    --dropped                                     # Mark it done as not going to be done
] {
    let found = resolve-task-arg $task $project
    if $found == null {
        error make { msg: $"Task '($task)' not found" }
    }
    let label = $"($found.project)/($found.topic)/($found.task)"
    if $dropped {
        meta-set-done $found.project $found.topic $found.task true true
        print $"Marked dropped: ($label)"
        return
    }
    if not $force {
        let aspects = (task-aspects $found)
        let unfinished = ($aspects | where {|a| $a.state not-in ["reported" "done" "closed"] })
        if ($unfinished | is-not-empty) {
            let names = ($unfinished | each {|a| $"($a.name) \(($a.state)\)" } | str join ", ")
            error make { msg: $"($found.task) has unfinished aspects: ($names) — finish or 'hwt aspect close' them, or pass -f" }
        }
        let unsettled = (task-pr-refusal $found $aspects)
        if $unsettled != null {
            error make { msg: $"($found.task) ($unsettled) — 'hwt done --dropped' if it will not be done, or pass -f" }
        }
    }
    meta-set-done $found.project $found.topic $found.task true
    print $"Marked done: ($label)"
}

def task-pr-urls [t: record, aspects: list] {
    let prs_file = ($NOTES_BASE | path join $t.project $t.topic $t.task "prs.json")
    let listed = if ($prs_file | path exists) {
        try { open --raw $prs_file | from json | each {|p| $p.url? } } catch { [] }
    } else { [] }
    $listed | append ($aspects | each {|a| $a.pr }) | compact | uniq
}

def task-pr-refusal [t: record, aspects: list] {
    let urls = (task-pr-urls $t $aspects)
    if ($urls | is-empty) {
        return (if ($aspects | is-empty) { "has no pull request" } else { null })
    }
    let states = ($urls | each {|u| { url: $u, state: (pr-state $u) } })
    let unsettled = ($states | where {|p| $p.state not-in ["MERGED" "CLOSED"] })
    if ($unsettled | is-not-empty) {
        let names = ($unsettled | each {|p| $"($p.url) \(($p.state | default 'unreadable')\)" } | str join ", ")
        return $"has pull requests not merged or closed: ($names)"
    }
    if ($states | where state == "MERGED" | is-empty) { return "has no merged pull request" }
    null
}

# Mark a task active again, clearing a drop
export def "hwt undone" [
    task?: string@task-completions                # Task (defaults to cwd's task)
    --project (-p): string@project-completions    # Disambiguate across projects
] {
    let found = resolve-task-arg $task $project
    if $found == null {
        error make { msg: $"Task '($task)' not found" }
    }
    meta-set-done $found.project $found.topic $found.task false
    print $"Marked active: ($found.project)/($found.topic)/($found.task)"
}

# Mark a task blocked, the current directory's unless --task names one. --until
# is the date the block lifts, --reason what it is waiting on, --pr a pull request
# it is waiting on; all optional. A merged PR lifts the block as a passed date
# does. A closed one holds it, since nothing will land. Replaces any earlier
# block on the task. Errors when the task cannot be found.
export def "hwt block" [
    --until (-u): string    # YYYY-MM-DD the block lifts
    --reason (-r): string   # Why it's blocked
    --pr: string            # URL of the PR it waits on
    --task: string@task-completions               # Task (defaults to cwd's task)
    --project (-p): string@project-completions    # Disambiguate across projects
] {
    let found = resolve-task-arg $task $project
    if $found == null {
        error make { msg: $"Task '($task)' not found" }
    }
    mut blocked = {}
    if ($until | is-not-empty) { $blocked = ($blocked | upsert until $until) }
    if ($reason | is-not-empty) { $blocked = ($blocked | upsert reason $reason) }
    if ($pr | is-not-empty) {
        $blocked = ($blocked | upsert pr $pr)
        let state = (pr-state $pr)
        if $state != null { $blocked = ($blocked | upsert pr_state $state) }
    }
    meta-set-blocked $found.project $found.topic $found.task $blocked
    let until_msg = if ($until | is-not-empty) { $" until ($until)" } else { "" }
    print $"Blocked: ($found.project)/($found.topic)/($found.task)($until_msg)"
}

# Unblock a task, the current directory's unless --task names one.
export def "hwt unblock" [
    --task: string@task-completions               # Task (defaults to cwd's task)
    --project (-p): string@project-completions    # Disambiguate across projects
] {
    let found = resolve-task-arg $task $project
    if $found == null {
        error make { msg: $"Task '($task)' not found" }
    }
    meta-set-blocked $found.project $found.topic $found.task null
    print $"Unblocked: ($found.project)/($found.topic)/($found.task)"
}

# List blocked + ready (block-lifted) tasks. Ready sorts first — a daily
# "what's waiting on me / what just freed up" view. Asks GitHub about each PR a
# block waits on, unless it has merged or closed, and records what changed.
export def "hwt blocked" [] {
    ensure-worktree-dir
    known-tasks
    | each {|t|
        if $t.done { return null }
        refresh-block-pr $t
        let block = (task-block-info $t.path)
        if $block == null { return null }
        {
            project: $t.project
            topic: $t.topic
            task: $t.task
            state: (if $block.ready { "ready" } else { "blocked" })
            until: $block.until
            reason: $block.reason
            pr: $block.pr
            pr_state: $block.pr_state
        }
    }
    | compact
    | sort-by { |r| if $r.state == "ready" { 0 } else { 1 } } project topic task
}

# List projects with task counts
export def "hwt projects" [] {
    ensure-worktree-dir
    let all = (known-tasks)
    $all
    | get project
    | uniq
    | each {|project|
        let tasks = ($all | where project == $project)
        {
            project: $project
            topics: ($tasks | get topic | uniq | length)
            tasks: ($tasks | length)
            open: ($tasks | where { not $in.done } | length)
            checked_out: ($tasks | where present | length)
            done: (tasks-all-done $tasks)
            has_repo: (($PROJECTS_BASE | path join $project) | path exists)
        }
    }
    | sort-by done project
}

# List topics with task counts
export def "hwt topics" [
    --project (-p): string@project-completions  # Filter by project
] {
    ensure-worktree-dir
    known-tasks
    | where {|t| ($project == null) or ($t.project == $project) }
    | group-by { |t| $"($t.project)/($t.topic)" }
    | items {|key, rows|
        let first = ($rows | first)
        {
            project: $first.project
            topic: $first.topic
            tasks: ($rows | length)
            open: ($rows | where { not $in.done } | length)
            done: (tasks-all-done $rows)
            task_list: ($rows | get task | str join ", ")
        }
    }
    | sort-by done project topic
}

# List all tasks
export def "hwt tasks" [] {
    ensure-worktree-dir
    known-tasks | each {|t|
        let block = (task-block-info $t.path)
        {
            project: $t.project
            topic: $t.topic
            task: $t.task
            present: $t.present
            state: (task-state $t.path)
            until: (if $block == null { null } else { $block.until })
            reason: (if $block == null { null } else { $block.reason })
        }
    }
}

def last-active [project: string, topic: string, task: string] {
    let notes_dir = ($NOTES_BASE | path join $project $topic $task)
    try {
        ls $notes_dir
        | where type == file
        | get name
        | each { path basename }
        | where { $in =~ '^\d{4}-\d{2}-\d{2}\.md$' }
        | each { str replace '.md' '' }
        | sort -r
        | first
    } catch { "—" }
}

# Tree view: project / topic / task, with last-active date and state
export def "hwt tree" [] {
    ensure-worktree-dir

    let all = (known-tasks)
    let projects = ($all | get project | uniq | sort)

    for project in $projects {
        let project_tasks = ($all | where project == $project)
        let project_done = (tasks-all-done $project_tasks)

        if $project_done {
            print $"(ansi dark_gray)($project)  \(done\)(ansi reset)"
        } else {
            print $"(ansi cyan_bold)($project)(ansi reset)"
        }

        let topics = ($project_tasks | get topic | uniq | sort)
        let last_topic_idx = (($topics | length) - 1)

        for t_idx in 0..$last_topic_idx {
            let topic = ($topics | get $t_idx)
            let topic_tasks = ($project_tasks | where topic == $topic)
            let topic_last = ($t_idx == $last_topic_idx)
            let topic_prefix = if $topic_last { "└── " } else { "├── " }
            let child_indent = if $topic_last { "    " } else { "│   " }
            let topic_done = (tasks-all-done $topic_tasks)

            if $topic_done {
                print $"($topic_prefix)(ansi dark_gray)($topic)  \(done\)(ansi reset)"
            } else {
                print $"($topic_prefix)(ansi blue_bold)($topic)(ansi reset)"
            }

            let tasks = ($topic_tasks
                | sort-by task
                | sort-by { |x|
                    match (task-state $x.path) {
                        "ready" => 0
                        "active" => 1
                        "blocked" => 2
                        _ => 3
                    }
                  })

            let last_task_idx = (($tasks | length) - 1)
            for k_idx in 0..$last_task_idx {
                let row = ($tasks | get $k_idx)
                let task = $row.task
                let prefix = if ($k_idx == $last_task_idx) { "└── " } else { "├── " }
                let done = $row.done
                let block = (task-block-info $row.path)
                let active = (last-active $project $topic $task)

                let color = if $done {
                    (ansi dark_gray)
                } else if ($block != null) and $block.ready {
                    (ansi magenta_bold)
                } else if ($block != null) {
                    (ansi yellow)
                } else if not $row.present {
                    (ansi dark_gray)
                } else {
                    (ansi green)
                }
                let suffix = if $done {
                    "  (done)"
                } else if ($block != null) and $block.ready {
                    let u = if ($block.pr_state == "MERGED") { $" \(merged ($block.pr)\)" } else if ($block.until | is-not-empty) { $" \(block lifted ($block.until)\)" } else { "" }
                    $"  ⚑ READY($u)"
                } else if ($block != null) {
                    let u = if ($block.until | is-not-empty) { $" until ($block.until)" } else { "" }
                    let r = if ($block.reason | is-not-empty) { $": ($block.reason)" } else { "" }
                    let p = if ($block.pr | is-not-empty) { $" on ($block.pr)" } else { "" }
                    $"  ⏸ blocked($u)($p)($r)"
                } else if not $row.present {
                    "  (removed)"
                } else {
                    ""
                }
                print $"($child_indent)($prefix)($color)($task)(ansi reset)  (ansi dark_gray)($active)($suffix)(ansi reset)"
            }
        }
    }

    let orphans = (orphan-worktrees)
    if ($orphans | is-not-empty) {
        print ""
        print $"(ansi yellow)orphan worktrees \(no task.json\)(ansi reset)"
        for o in $orphans {
            print $"  (ansi yellow)($o.project)/($o.topic)/($o.task)(ansi reset)"
        }
    }
}

# Git status of all worktrees
export def "hwt status" [] {
    hwt list | where present | each {|tree|
        let dirty = try { ^git -C $tree.path status --porcelain | lines | length } catch { 0 }
        let up = (do -i { ^git -C $tree.path rev-parse --abbrev-ref '@{upstream}' } | complete)
        let ahead_behind = if $up.exit_code != 0 {
            { behind: 0, ahead: 0 }
        } else {
            let counts = (do -i {
                ^git -C $tree.path rev-list --left-right --count $"($up.stdout | str trim)...HEAD"
            } | complete)
            if $counts.exit_code != 0 {
                { behind: 0, ahead: 0 }
            } else {
                try {
                    $counts.stdout | str trim | split row "\t"
                    | { behind: ($in.0 | into int), ahead: ($in.1 | into int) }
                } catch {
                    { behind: 0, ahead: 0 }
                }
            }
        }
        $tree | merge { dirty: $dirty, ahead: $ahead_behind.ahead, behind: $ahead_behind.behind }
    }
    | select project topic task branch done blocked ready dirty ahead behind path
}

# List worktrees with no task.json in the notes repo. These are what hdash offers
# to Adopt: on disk, and recorded nowhere.
export def "hwt orphans" [] {
    orphan-worktrees | select project topic task path
}

# Prune stale worktree references across all projects
export def "hwt prune" [] {
    let repos = try {
        ls $PROJECTS_BASE | where type == dir | get name | where { is-git-repo $in }
    } catch { [] }

    for repo in $repos {
        print $"Pruning stale worktrees for ($repo | path basename)..."
        ^git -C $repo worktree prune
    }
    print "Done"
}

# Fetch/pull the default branch on all projects
export def "hwt refresh" [
    --dry-run (-n)   # Show what would be done without doing it
] {
    let repos = try {
        ls $PROJECTS_BASE | where type == dir | get name | where { is-git-repo $in }
    } catch { [] }

    mut dirty = []

    for repo in $repos {
        let name = ($repo | path basename)

        let target = (
            ["main" "master"]
            | where {|c|
                (ref-exists $repo $"refs/heads/($c)") or (ref-exists $repo $"refs/remotes/origin/($c)")
            }
            | get -o 0
        )

        if $target == null {
            print $"($name): skipped \(no main/master branch\)"
            continue
        }

        let current_branch = try { ^git -C $repo branch --show-current | str trim } catch { "" }

        if $dry_run {
            print $"($name): would update ($target)"
            continue
        }

        print $"($name): fetching..."
        try {
            do -i { ^git -C $repo fetch origin --prune } | ignore

            if (^git -C $repo status --porcelain | str trim | is-not-empty) {
                $dirty = ($dirty | append $"($name) \(on ($current_branch)\)")
                continue
            }

            if $current_branch != $target {
                do -i { ^git -C $repo checkout $target } | ignore
            }
            do -i { ^git -C $repo pull --ff-only origin $target } | ignore

            if $current_branch != $target {
                print $"  ($name): updated ($target) \(was on ($current_branch)\)"
            } else {
                print $"  ($name): updated ($target)"
            }
        } catch {|e|
            print $"  ($name): error — ($e.msg)"
        }
    }

    if ($dirty | is-not-empty) {
        print "Skipped (dirty working tree):"
        for entry in $dirty { print $"  - ($entry)" }
    }
    print "Done"
}

# Start an agent in a worktree, idle: Claude Code on the hobby account, or Mistral
# Vibe with `--agent vibe`
export def --env "hwt agent" [
    task: string@live-task-completions           # Task name
    --project (-p): string@project-completions   # Disambiguate across projects
    --agent (-a): string                         # claude (default) or vibe
] {
    let agent = (agent-command ($agent | default "claude"))
    let found = find-task $task $project
    if $found == null {
        error make { msg: $"Task '($task)' not found" }
    }
    print $"Starting ($agent.label) in ($found.path)"
    cd $found.path
    run-external $agent.command
}

def agent-command [agent: string] {
    match $agent {
        "claude" => { command: "chobby", label: "Claude Code (hobby account)" }
        "vibe" => { command: "vibe", label: "Mistral Vibe" }
        _ => { error make { msg: $"an agent is claude or vibe, not '($agent)'" } }
    }
}

# Open an alacritty window with an hcdev session for every open (not-done) task.
# Skips tasks whose session is already running.
export def "hwt sessions" [
    --dry-run (-n)   # Show what would open without opening anything
] {
    ensure-worktree-dir

    let tasks = (known-tasks
        | where present
        | where { not $in.done }
        | each {|t| $t | merge { session: (hcdev-session-name $t.project $t.topic $t.task) } })

    let running = (try { zellij list-sessions --no-formatting | lines } catch { [] })
    let already = ($tasks | where {|t| session-running $running $t.session })
    let to_open = ($tasks | where {|t| not (session-running $running $t.session) })

    for t in $already { print $"skip \(running\):     ($t.session)" }

    if ($to_open | is-empty) {
        print "No new sessions to open."
        return
    }

    for t in $to_open {
        if $dry_run {
            print $"would open: ($t.session)  [($t.path)]"
        } else {
            print $"opening: ($t.session)"
            hcdev-spawn-window $t.path $t.session $"hcdev wt '($t.task)' --project '($t.project)' --topic '($t.topic)'"
        }
    }
}

def sync-checkouts [project?: string] {
    let repos = try {
        ls $PROJECTS_BASE | where type == dir | get name
        | where { $in != $NOTES_REPO }
        | where { is-git-repo $in }
        | each {|p| { kind: "repo", project: ($p | path basename), name: "", path: $p } }
    } catch { [] }

    let trees = (known-tasks | where present
        | each {|t| { kind: "worktree", project: $t.project, name: $"($t.topic)/($t.task)", path: $t.path } })

    let orphans = (orphan-worktrees
        | each {|t| { kind: "orphan", project: $t.project, name: $"($t.topic)/($t.task)", path: $t.path } })

    let all = ($repos | append $trees | append $orphans)
    if $project == null { $all } else { $all | where project == $project }
}

def git-out [path: path, args: list<string>] {
    let r = (do -i { ^git -C $path ...$args } | complete)
    if $r.exit_code == 0 { $r.stdout | str trim } else { "" }
}

def sync-host [] {
    let h = ($env.HOBBY_MACHINE? | default "")
    if ($h | is-not-empty) { $h } else { (sys host).hostname | split row "." | get 0 }
}

def plural [n: int, word: string] {
    if $n == 1 { $"($n) ($word)" } else { $"($n) ($word)s" }
}

def sync-scan-one [c: record] {
    let p = $c.path
    let opted_out = ((git-out $p ["config" "--get" "hobby.sync"]) == "false")
    let has_head = ((do -i { ^git -C $p rev-parse --verify --quiet HEAD } | complete).exit_code == 0)
    let remote = (git-out $p ["remote"] | lines | get -o 0 | default "")
    let porcelain = (git-out $p ["status" "--porcelain"] | lines | where { $in | is-not-empty })
    let untracked = ($porcelain | where {|l| $l | str starts-with "??" } | length)
    let dirty = (($porcelain | length) - $untracked)

    let unpushed = if ($remote | is-empty) or (not $has_head) { 0 } else {
        (git-out $p ["log" "--branches" "--not" "--remotes" "--format=%H"] | lines
            | where { $in | is-not-empty } | length)
    }

    let state = if $opted_out { "skipped"
        } else if not $has_head { "unborn"
        } else if ($remote | is-empty) { "no-remote"
        } else if ($unpushed > 0) or ($dirty > 0) or ($untracked > 0) { "unsynced"
        } else { "ok" }

    $c | merge {
        branch: (git-out $p ["branch" "--show-current"])
        remote: $remote
        unpushed: $unpushed
        dirty: $dirty
        untracked: $untracked
        state: $state
    }
}

def sync-fetch-one [row: record] {
    if ($row.remote | is-empty) { return { ok: false, err: "no remote" } }
    let a = (do -i { ^git -C $row.path fetch --prune $row.remote } | complete)
    if $a.exit_code != 0 {
        return { ok: false, err: ($a.stderr | str trim | lines | last | default "fetch failed") }
    }
    { ok: true, err: "" }
}

def sync-tracking [path: path] {
    let up = (git-out $path ["rev-parse" "--abbrev-ref" "@{upstream}"])
    if ($up | is-empty) { return { ahead: 0, behind: 0, upstream: "" } }
    let counts = (git-out $path ["rev-list" "--left-right" "--count" $"($up)...HEAD"])
    if ($counts | is-empty) { return { ahead: 0, behind: 0, upstream: $up } }
    try {
        $counts | split row "\t" | { ahead: ($in.1 | into int), behind: ($in.0 | into int), upstream: $up }
    } catch {
        { ahead: 0, behind: 0, upstream: $up }
    }
}

def sync-pull-one [row: record] {
    let label = $"  ($row.project)(if ($row.name | is-empty) { '' } else { $'/($row.name)' })"

    if ($row.branch | is-empty) {
        print $"($label)  skipped — detached HEAD"
        return
    }
    let t = (sync-tracking $row.path)
    if ($t.upstream | is-empty) {
        print $"($label)  skipped — no upstream"
        return
    }
    if $t.behind == 0 {
        return
    }
    if $t.ahead > 0 {
        print $"($label)  skipped — diverged \(($t.ahead) local / ($t.behind) remote\)"
        return
    }
    if ($row.dirty + $row.untracked) > 0 {
        print $"($label)  skipped — behind ($t.behind), dirty \(($row.dirty + $row.untracked) files\)"
        return
    }

    let before = (git-out $row.path ["rev-parse" "--short" "HEAD"])
    let r = (do -i { ^git -C $row.path merge --ff-only $t.upstream } | complete)
    if $r.exit_code != 0 {
        print $"($label)  FAILED: ($r.stderr | str trim | lines | last)"
        return
    }
    let after = (git-out $row.path ["rev-parse" "--short" "HEAD"])
    print $"($label)  ($row.branch)  ff  ($before)..($after) \(($t.behind)\)"
}

def sync-wip-commit [row: record] {
    let p = $row.path
    let staged = (do -i { ^git -C $p add --all } | complete)
    if $staged.exit_code != 0 {
        print $"    FAILED to stage: ($staged.stderr | str trim | lines | last)"
        return false
    }
    if (do -i { ^git -C $p diff --cached --quiet } | complete).exit_code == 0 {
        print $"    nothing to snapshot \(all changes ignored\)"
        return true
    }

    let notes = ($NOTES_BASE | path join $row.project $row.name)
    let msg = ([
        $"wip @ (sync-host): ($row.dirty) modified, ($row.untracked) untracked"
        ""
        "Uncommitted work picked up by `hwt sync` so it survives the machine."
        "Squash or amend it before this branch is reviewed."
    ] | append (if ($row.kind != "repo") and ($notes | path exists) { ["" $"notes: ($notes)"] } else { [] })
      | str join "\n")

    let c = (do -i { ^git -C $p commit --no-verify -m $msg } | complete)
    if $c.exit_code != 0 {
        print $"    FAILED to commit: ($c.stderr | str trim | lines | last)"
        return false
    }
    let sha = (git-out $p ["rev-parse" "--short" "HEAD"])
    print $"    wip ($sha) \(($row.dirty) modified, ($row.untracked) untracked\)"
    true
}

def sync-worktree-one [row: record] {
    let p = $row.path
    let label = (if ($row.name | is-empty) { $row.project } else { $"($row.project)/($row.name)" })

    if ($row.branch | is-empty) {
        print $"  ($label)  skipped — detached HEAD"
        return
    }

    let t0 = (sync-tracking $p)
    let dirt = ($row.dirty + $row.untracked)
    if $dirt == 0 and $t0.behind == 0 and $t0.ahead == 0 and ($t0.upstream | is-not-empty) {
        return
    }
    print $"  ($label) [($row.branch)]"

    if $dirt > 0 {
        if not (sync-wip-commit $row) { return }
    }

    let t = (sync-tracking $p)
    if ($t.upstream | is-not-empty) and ($t.behind > 0) {
        let r = (do -i { ^git -C $p rebase $t.upstream } | complete)
        if $r.exit_code != 0 {
            do -i { ^git -C $p rebase --abort } | ignore
            print $"    rebase onto ($t.upstream) failed, aborted — ($r.stderr | str trim | lines | last)"
            return
        }
        print $"    rebased onto ($t.upstream) \(($t.behind) commits\)"
    }

    let t2 = (sync-tracking $p)
    let ahead = if ($t2.upstream | is-not-empty) { $t2.ahead } else {
        (git-out $p ["log" "--format=%H" $row.branch "--not" "--remotes"] | lines
            | where { $in | is-not-empty } | length)
    }
    if $ahead == 0 { return }

    let args = if ($t2.upstream | is-empty) {
        ["push" "-u" $row.remote $row.branch]
    } else {
        ["push" $row.remote $row.branch]
    }
    let pushed = (do -i { ^git -C $p ...$args } | complete)
    if $pushed.exit_code == 0 {
        print $"    pushed ($row.branch) \(($ahead) commits\)"
    } else {
        print $"    FAILED to push ($row.branch): ($pushed.stderr | str trim | lines | last)"
    }
}

def sync-notes-session [] {
    print ""
    if not ($NOTES_REPO | path exists) {
        print $"notes: no checkout at ($NOTES_REPO) — run `just clone-notes` in hobby-tooling"
        return
    }
    let agent = (agent-command ($env.HOBBY_AGENT? | default "claude"))
    if (which $agent.command | is-empty) {
        print $"notes: `($agent.command)` is not on PATH — run `just install-chobby` in hobby-tooling, or install Vibe"
        return
    }
    if ($env.CLAUDECODE? | default "") == "1" or ($env.VIBE_SESSION? | is-not-empty) {
        print "notes: already inside an agent session, so not starting a second one. Run:"
        print $"  cd ($NOTES_REPO); ($agent.command) '/sync-notes'"
        return
    }
    print $"notes: starting ($agent.label) on /sync-notes in ($NOTES_REPO)"
    cd $NOTES_REPO
    run-external $agent.command "/sync-notes"
}

# Bring every checkout on this disk into line with its remote.
#
# Three populations, three treatments, and that split is what the flags used to
# be — the command acts, and there is no report-only mode, because the report was
# the thing being replaced:
#
#   main checkouts   fetch and fast-forward, nothing else. A clone under
#                    ~/fun_repos is where things are read and tried, so its local
#                    commits and its dirty tree are scratch rather than work in
#                    flight; anything that is not a fast-forward is named in the
#                    summary for a decision.
#   worktrees        wip-commit the working tree, rebase onto the upstream, push.
#                    A task branch exists to become a PR, so it is meant to
#                    travel, and the wip commit is what lets the rebase run over a
#                    tree that is mid-edit.
#   the notes repo   an agent session running `/sync-notes`, because its conflicts
#                    and its commit messages are prose. The agent is Claude, or
#                    Vibe when $env.HOBBY_AGENT is `vibe`.
export def "hwt sync" [
    --project (-p): string@project-completions   # Limit to one project
] {
    let rows = (sync-checkouts $project | each {|c| sync-scan-one $c })
    let live = ($rows | where state != "skipped")
    let fetchable = ($live | where {|r| ($r.remote | is-not-empty) and $r.state != "unborn" })

    print $"fetching ($fetchable | length) checkouts..."

    let fetched = ($fetchable | par-each {|r| { row: $r, res: (sync-fetch-one $r) } })
    for f in ($fetched | where {|f| not $f.res.ok }) {
        print $"  ($f.row.project): fetch failed — ($f.res.err)"
    }

    let repos = ($fetchable | where kind == "repo")
    let trees = ($fetchable | where kind != "repo")

    print ""
    print $"main checkouts \(($repos | length)\) — fast-forward only:"
    for r in $repos { sync-pull-one $r }

    print ""
    print $"worktrees \(($trees | length)\) — wip, rebase, push:"
    for r in $trees { sync-worktree-one $r }

    let held = ($repos | where unpushed > 0)
    if ($held | is-not-empty) {
        print ""
        print $"(plural ($held | length) 'main checkout') holding commits no remote has \(sync only pulls these\):"
        for r in $held { print $"  ($r.project) — ($r.unpushed) commits; git -C ($r.path) push" }
    }
    let unborn = ($live | where state == "unborn")
    if ($unborn | is-not-empty) {
        print ""
        print $"(plural ($unborn | length) 'checkout') with no commits at all — every file untracked:"
        for r in $unborn { print $"  ($r.project) — ($r.path)" }
    }
    let no_remote = ($live | where state == "no-remote")
    if ($no_remote | is-not-empty) {
        print ""
        print $"(plural ($no_remote | length) 'checkout') with commits but nowhere to push them:"
        for r in $no_remote { print $"  ($r.project) — gh repo create julianbieber/($r.project) --private --source ($r.path)" }
    }

    sync-notes-session
}
