# Finding the task a tool call means, for scripts that have the hwt and hcdev commands in scope.

def describe-tasks [rows: list] {
    $rows | each {|t| $"($t.project)/($t.topic)/($t.task)" } | str join ", "
}

def pick [a: record] {
    let project = $a.project?
    let topic = $a.topic?
    if $a.task? == null {
        if $project != null {
            error make { msg: "`project` only says which `task` is meant: give both, or neither for this session's own task" }
        }
        return null
    }
    let pool = (hwt tasks
        | where {|t| $project == null or $t.project == $project }
        | where {|t| $topic == null or $t.topic == $topic })
    let hits = ($pool | where task == $a.task)
    if ($hits | length) == 1 { return ($hits | first) }
    if ($hits | is-not-empty) {
        error make { msg: $"Several tasks are named '($a.task)': (describe-tasks $hits). Say which by `project`, or by `topic` where the tool takes one" }
    }
    let wanted = ($a.task | str downcase)
    let near = ($pool | where {|t| ($t.task | str downcase | str contains $wanted) or ($wanted | str contains ($t.task | str downcase)) } | first 8)
    let hint = if ($near | is-empty) { "task_list lists them" } else { $"similar: (describe-tasks $near)" }
    error make { msg: $"No task is named exactly '($a.task)'; ($hint)" }
}

def has-window [session: string] {
    (hcdev-session-live $session) and (^zellij --session $session action list-clients | lines | skip 1 | is-not-empty)
}

def own [] {
    try { hwt aspect here } catch { null }
}

def refuse-own [t: record, what: string] {
    let me = (own)
    if $me != null and [$me.project $me.topic $me.task] == [$t.project $t.topic $t.task] {
        error make { msg: $"($t.task) is the task this session works on; ($what)" }
    }
}
