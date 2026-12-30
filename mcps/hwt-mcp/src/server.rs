//! The MCP tools an agent session manages hobby tasks, aspects and their terminals with.

use rmcp::{
    ErrorData as McpError, ServerHandler,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig},
    schemars::{self, JsonSchema},
    tool, tool_handler, tool_router,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::command::{CommandError, Reply, Runner};

#[derive(Debug, Default, Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    /// Everything not done, blocked tasks included.
    #[default]
    Open,
    /// Waiting on a date, a PR or something else outside.
    Blocked,
    /// Was blocked, and what it waited for has happened.
    Ready,
    Done,
    All,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AspectKind {
    /// Answered in the aspect's `findings.md`.
    Research,
    /// Finished by a merged pull request.
    Code,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Split,
    Frame,
    Plan,
    Implement,
    Verify,
    Land,
    Close,
    /// The one working stage of a research aspect.
    Answer,
    /// A task that was split, whose work is in its aspects.
    Aspects,
    Done,
}

#[derive(Debug, Default, Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Helix beside the agent, with a `run` pane.
    #[default]
    Editor,
    /// The agent beside an overview of the task, with no editor.
    Claude,
}

#[derive(Debug, Default, Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    #[default]
    Claude,
    Vibe,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ProjectFilter {
    /// Only this project.
    pub project: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ListParams {
    /// Only this project.
    pub project: Option<String>,
    /// Only this topic.
    pub topic: Option<String>,
    #[serde(default)]
    pub state: TaskState,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct NewTaskParams {
    /// Names the task, its directory and its branch: a plain slug.
    pub task: String,
    /// The group the task is filed under; `topic_list` has the existing ones.
    pub topic: String,
    /// Directory name under `~/fun_repos`. Default: this session's project.
    pub project: Option<String>,
    /// What a new branch is cut from. Default: the branch's own remote when there is one, else
    /// whatever the project's main checkout has checked out.
    pub base: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct FromPrParams {
    /// `https://github.com/<owner>/<repo>/pull/<n>`
    pub url: String,
    /// Needed only when no task's notes record this pull request.
    pub topic: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct NamedTask {
    /// The task's exact name.
    pub task: String,
    /// Needed only when several projects have a task of this name.
    pub project: Option<String>,
}

/// A task that has to be named, in a tool that can tell topics apart.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct PlacedTask {
    /// The task's exact name.
    pub task: String,
    /// Needed only when several projects have a task of this name.
    pub project: Option<String>,
    /// Needed only when several topics have a task of this name.
    pub topic: Option<String>,
}

/// A task, this session's own when none is named.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct AnyTask {
    /// The task's exact name. Default: the task this session was started in.
    pub task: Option<String>,
    /// Given only with `task`, when several projects have one of that name.
    pub project: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct DoneParams {
    /// Record that the task will not be done. Skips the checks, so only when the user said so.
    #[serde(default)]
    pub dropped: bool,
    #[serde(flatten)]
    pub task: AnyTask,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct BlockParams {
    /// The date the block lifts, `YYYY-MM-DD`.
    pub until: Option<String>,
    /// What the task waits for.
    pub reason: Option<String>,
    /// URL of a pull request the task waits for; its merge lifts the block.
    pub pr: Option<String>,
    #[serde(flatten)]
    pub task: AnyTask,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct NewAspectParams {
    /// A lowercase slug; `main` is taken.
    pub name: String,
    /// The question to answer or the change to make, in one line. Seeds `brief.md`.
    pub goal: String,
    pub kind: AspectKind,
    /// The branch it is cut from and its PR targets. Default: the default branch.
    pub base: Option<String>,
    /// Aspects of the same task that have to finish first. Replaces an earlier list.
    pub after: Option<Vec<String>>,
    #[serde(flatten)]
    pub task: AnyTask,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct StartAspectParams {
    pub name: String,
    /// Open its tab when the task's session is running.
    #[serde(default = "yes")]
    pub open_tab: bool,
    /// Rebase an aspect that is already checked out onto its base. Refused when it is dirty.
    #[serde(default)]
    pub rebase: bool,
    #[serde(flatten)]
    pub task: AnyTask,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct CloseAspectParams {
    pub name: String,
    #[serde(flatten)]
    pub task: AnyTask,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct StageParams {
    pub stage: Stage,
    /// What the user has to decide or do before the work goes on. Left out, an earlier one is
    /// cleared.
    pub waiting_on: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct OpenSessionParams {
    #[serde(flatten)]
    pub task: PlacedTask,
    #[serde(default)]
    pub mode: Mode,
    #[serde(default)]
    pub agent: Agent,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct PaneCommand {
    /// A command line for nushell, the shell in the pane.
    pub command: String,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct StartAppParams {
    /// Absolute path of the directory for `play.log` and `play.pid`; not where the command
    /// runs, which is this session's worktree.
    pub dir: String,
    /// A command line for `sh`.
    pub command: String,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct StopAppParams {
    /// The directory `app_start` was given.
    pub dir: String,
}

fn yes() -> bool {
    true
}

#[derive(Clone)]
pub struct HwtServer {
    runner: Runner,
}

#[tool_router]
impl HwtServer {
    pub fn new(runner: Runner) -> Self {
        Self { runner }
    }

    #[tool(
        description = "Which task and aspect this session works on, and where its files are: project, topic, task, name (the aspect's, null for the task's own work), kind, state, base branch, after (aspects it waits for), worktree, record (directory of its build-task.json, plan and other stage files), task_notes and brief."
    )]
    async fn task_here(&self) -> Result<CallToolResult, McpError> {
        self.nu("hwt aspect here", json!({})).await
    }

    #[tool(
        description = "Tasks with project, topic, state and what a blocked one waits for. `present` says whether it is checked out. `blocked` and `ready` ask GitHub about the pull requests waited for."
    )]
    async fn task_list(
        &self,
        Parameters(p): Parameters<ListParams>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "let rows = if $a.state in [blocked ready] {
                hwt blocked | where state == $a.state
            } else {
                hwt tasks | where {|t| $a.state == 'all' or (($t.state == 'done') == ($a.state == 'done')) }
            }
            $rows
            | where {|t| $a.project == null or $t.project == $a.project }
            | where {|t| $a.topic == null or $t.topic == $a.topic }",
            p,
        )
        .await
    }

    #[tool(description = "The topics tasks are filed under, per project, with their tasks.")]
    async fn topic_list(
        &self,
        Parameters(p): Parameters<ProjectFilter>,
    ) -> Result<CallToolResult, McpError> {
        self.nu("hwt topics --project $a.project", p).await
    }

    #[tool(
        description = "Git state of every checked-out task: branch, number of dirty files, commits ahead of and behind the upstream, and path. An aspect's worktree is not included."
    )]
    async fn task_git_status(
        &self,
        Parameters(p): Parameters<ProjectFilter>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "hwt status | where {|t| $a.project == null or $t.project == $a.project }",
            p,
        )
        .await
    }

    #[tool(description = "Worktrees on disk that no task in the notes records.")]
    async fn orphan_list(&self) -> Result<CallToolResult, McpError> {
        self.nu("hwt orphans", json!({})).await
    }

    #[tool(
        description = "Create a task: its worktree, branch and notes directory. Returns the worktree's path. A task that is already checked out is left as it is. Opens nothing; `session_open` does. For part of the current task use `aspect_new`."
    )]
    async fn task_new(
        &self,
        Parameters(p): Parameters<NewTaskParams>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "hwt new $a.task --project $a.project --topic $a.topic --base $a.base --no-cd",
            p,
        )
        .await
    }

    #[tool(
        description = "Check out a GitHub pull request as a task, in the task whose notes record it when there is one. Returns the worktree's path."
    )]
    async fn task_from_pr(
        &self,
        Parameters(p): Parameters<FromPrParams>,
    ) -> Result<CallToolResult, McpError> {
        self.nu("hwt pr $a.url --topic $a.topic --no-cd", p).await
    }

    #[tool(
        description = "Check out a task again whose worktree was removed, with its started aspects. Returns the worktree's path."
    )]
    async fn task_restore(
        &self,
        Parameters(p): Parameters<PlacedTask>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "let t = (pick $a)
            hwt restore $t.task --project $t.project --topic $t.topic --no-cd",
            p,
        )
        .await
    }

    #[tool(
        description = "Remove a task's worktree and its aspects'. Branches and notes stay, so `task_restore` brings it back. Refused when one of them is dirty, and for the task this session works on."
    )]
    async fn task_remove(
        &self,
        Parameters(p): Parameters<NamedTask>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "let t = (pick $a)
            refuse-own $t 'its worktree cannot be removed from inside'
            hwt rm $t.task --project $t.project",
            p,
        )
        .await
    }

    #[tool(
        description = "Mark a task done. Refused while an aspect is unfinished, a pull request is open, or none has merged; the refusal names what is missing."
    )]
    async fn task_done(
        &self,
        Parameters(p): Parameters<DoneParams>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "let t = (pick $a)
            hwt done $t.task? --project $t.project? --dropped=$a.dropped",
            p,
        )
        .await
    }

    #[tool(description = "Mark a done or dropped task active again.")]
    async fn task_undone(
        &self,
        Parameters(p): Parameters<AnyTask>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "let t = (pick $a)
            hwt undone $t.task? --project $t.project?",
            p,
        )
        .await
    }

    #[tool(
        description = "Mark a task blocked, until a date, until a pull request merges, or for a reason. Replaces an earlier block."
    )]
    async fn task_block(
        &self,
        Parameters(p): Parameters<BlockParams>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "let t = (pick $a)
            hwt block --until $a.until --reason $a.reason --pr $a.pr --task $t.task? --project $t.project?",
            p,
        )
        .await
    }

    #[tool(description = "Remove a task's block.")]
    async fn task_unblock(
        &self,
        Parameters(p): Parameters<AnyTask>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "let t = (pick $a)
            hwt unblock --task $t.task? --project $t.project?",
            p,
        )
        .await
    }

    #[tool(
        description = "A task's aspects with kind, state, goal, base, after, outcome, open_items, pull request and its live state, and whether each is checked out. Read this for any question about their progress."
    )]
    async fn aspect_list(
        &self,
        Parameters(p): Parameters<AnyTask>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "let t = (pick $a)
            hwt aspect list --task $t.task? --project $t.project?",
            p,
        )
        .await
    }

    #[tool(
        description = "Add an aspect to a task: notes only, nothing is checked out. Returns its notes directory, whose `brief.md` is to be filled in before `aspect_start`. An existing aspect keeps its notes and kind; a closed one is reopened."
    )]
    async fn aspect_new(
        &self,
        Parameters(p): Parameters<NewAspectParams>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "let t = (pick $a)
            let after = if $a.after == null { null } else { $a.after | str join ',' }
            hwt aspect new $a.name --goal $a.goal --kind $a.kind --base $a.base --after $after --task $t.task? --project $t.project?",
            p,
        )
        .await
    }

    #[tool(
        description = "Check out an aspect on the current tip of its base and open its tab, where an agent starts on it. Also reopens the tab of one already checked out. When the task's session is not open in a window, the aspect is only checked out, and a message says so. Returns the worktree's path."
    )]
    async fn aspect_start(
        &self,
        Parameters(p): Parameters<StartAspectParams>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "let picked = (pick $a)
            let t = if $picked != null { $picked } else { hwt aspect here }
            let session = (hcdev-session-name $t.project $t.topic $t.task)
            let shown = (has-window $session)
            let dir = (hwt aspect start $a.name --no-tab=(not ($a.open_tab and $shown)) --rebase=$a.rebase --task $t.task --project $t.project)
            if $a.open_tab and not $shown {
                if (hcdev-session-live $session) {
                    print $'No tab was opened: the session of ($t.task) runs without a window. After session_open, aspect_start opens it.'
                } else {
                    print $'No tab was opened: the session of ($t.task) is not running. session_open starts it with a tab for ($a.name).'
                }
            }
            $dir",
            p,
        )
        .await
    }

    #[tool(
        description = "Close an aspect that will not be worked on further: removes its worktree, keeps its notes and branch. Refused when the worktree is dirty. An aspect that finished its work does not need it."
    )]
    async fn aspect_close(
        &self,
        Parameters(p): Parameters<CloseAspectParams>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "let t = (pick $a)
            hwt aspect close $a.name --task $t.task? --project $t.project?",
            p,
        )
        .await
    }

    #[tool(
        description = "Record the stage this session's own work is in, and what it waits for the user to do. Shown on the dashboard."
    )]
    async fn aspect_stage(
        &self,
        Parameters(p): Parameters<StageParams>,
    ) -> Result<CallToolResult, McpError> {
        self.nu("hwt aspect stage $a.stage --waiting-on $a.waiting_on", p)
            .await
    }

    #[tool(description = "The running terminal sessions, each with the task it belongs to.")]
    async fn session_list(&self) -> Result<CallToolResult, McpError> {
        self.nu(
            "let running = (try { ^zellij list-sessions --no-formatting | lines } catch { [] }
                | where {|l| not ($l | str contains 'EXITED') }
                | each {|l| $l | split row ' ' | first })
            let tasks = (hwt tasks | select project topic task)
            $tasks | merge ($tasks | hcdev-session-names | wrap session) | where session in $running",
            json!({}),
        )
        .await
    }

    #[tool(
        description = "Open a task's terminal session in a new window, with a tab per started aspect. A session that runs without a window is attached, and keeps its mode and agent; one that has a window is left alone. The task has to be checked out."
    )]
    async fn session_open(
        &self,
        Parameters(p): Parameters<OpenSessionParams>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "let t = (pick $a)
            let tree = (hwt list --project $t.project --topic $t.topic --task $t.task | first)
            if not $tree.present {
                error make { msg: $'($t.task) is not checked out; task_restore does that' }
            }
            let session = (hcdev-session-name $t.project $t.topic $t.task)
            if (has-window $session) {
                print $'($session) is already open in a window'
                return $session
            }
            with-env {HOBBY_HWT_MCP_OPEN: ($t | merge {mode: $a.mode, agent: $a.agent} | to json --raw)} {
                hcdev-spawn-window $tree.path $'hcdev-($t.project)-($t.topic)-($t.task)' 'let o = ($env.HOBBY_HWT_MCP_OPEN | from json); hide-env HOBBY_HWT_MCP_OPEN; hcdev wt $o.task --project $o.project --topic $o.topic --claude=($o.mode == claude) --agent $o.agent'
            }
            $session",
            p,
        )
        .await
    }

    #[tool(
        description = "End a task's terminal session: every process running in its worktrees is stopped, agents included, and its window closes. Refused for the task this session works on."
    )]
    async fn session_close(
        &self,
        Parameters(p): Parameters<PlacedTask>,
    ) -> Result<CallToolResult, McpError> {
        self.nu(
            "let t = (pick $a)
            refuse-own $t 'its session cannot be closed from inside'
            hcdev close $t.task --project $t.project --topic $t.topic",
            p,
        )
        .await
    }

    #[tool(
        description = "Type a command into the `run` pane of this session's tab and press Enter, for the user to see it run. Its output does not come back. Fails in a tab without that pane."
    )]
    async fn run_pane_send(
        &self,
        Parameters(p): Parameters<PaneCommand>,
    ) -> Result<CallToolResult, McpError> {
        self.program("hrun", vec![p.command]).await
    }

    #[tool(
        description = "Set the command that `space l` in Helix runs in this worktree's `run` pane, replacing the earlier one."
    )]
    async fn run_pane_set(
        &self,
        Parameters(p): Parameters<PaneCommand>,
    ) -> Result<CallToolResult, McpError> {
        self.program("hrun", vec!["set".to_owned(), p.command])
            .await
    }

    #[tool(description = "The command `space l` in Helix runs in this worktree.")]
    async fn run_pane_show(&self) -> Result<CallToolResult, McpError> {
        self.program("hrun", vec!["show".to_owned()]).await
    }

    #[tool(
        description = "Start an application detached in this session's worktree, with its output in `<dir>/play.log`. Returns its process group. Refused while the one started with the same `dir` still runs."
    )]
    async fn app_start(
        &self,
        Parameters(p): Parameters<StartAppParams>,
    ) -> Result<CallToolResult, McpError> {
        self.program("happ", vec!["start".to_owned(), p.dir, p.command])
            .await
    }

    #[tool(
        description = "Stop the application `app_start` started with this `dir`, and everything it started. One that has already ended is no error."
    )]
    async fn app_stop(
        &self,
        Parameters(p): Parameters<StopAppParams>,
    ) -> Result<CallToolResult, McpError> {
        self.program("happ", vec!["stop".to_owned(), p.dir]).await
    }

    async fn nu(
        &self,
        body: &'static str,
        args: impl Serialize + Send + 'static,
    ) -> Result<CallToolResult, McpError> {
        let runner = self.runner.clone();
        answer(move || runner.nu(body, &args)).await
    }

    async fn program(
        &self,
        program: &'static str,
        args: Vec<String>,
    ) -> Result<CallToolResult, McpError> {
        let runner = self.runner.clone();
        answer(move || {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            runner.program(program, &args)
        })
        .await
    }
}

async fn answer(
    work: impl FnOnce() -> Result<Reply, CommandError> + Send + 'static,
) -> Result<CallToolResult, McpError> {
    let reply = tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| McpError::internal_error(e.to_string(), None))?;
    Ok(match reply {
        Ok(reply) => CallToolResult::success(vec![ContentBlock::text(json!(reply).to_string())]),
        Err(e) => CallToolResult::error(vec![ContentBlock::text(e.to_string())]),
    })
}

#[tool_handler]
impl ServerHandler for HwtServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Hobby tasks, their aspects, worktrees and terminal sessions. Use these tools instead of running hwt, hcdev, hrun or happ in a shell. A task named by nobody is the one this session was started in, wherever the shell has moved since. Success is {result, messages}, messages being what the command printed. `hwt sync`, `sweep`, `forget`, `refresh`, `prune`, `sessions` and every `--force` are the user's to run.",
        )
    }
}
