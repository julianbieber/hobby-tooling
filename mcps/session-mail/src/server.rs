//! The MCP tools an agent session sends and reads its task's mail with.

use std::path::PathBuf;

use rmcp::{
    ErrorData as McpError, ServerHandler,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig},
    schemars::{self, JsonSchema},
    tool, tool_handler, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::mail::{Kind, MailError};
use crate::post::Post;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SendParams {
    /// An aspect's name, `main` for the task's own session, or `*` for all but you.
    pub to: String,
    pub kind: Kind,
    /// Short; put anything long in a file and name it in `refs`.
    pub body: String,
    /// Paths the recipient should read.
    #[serde(default)]
    pub refs: Vec<String>,
}

#[derive(Clone)]
pub struct MailServer {
    post: Post,
    dir: PathBuf,
}

#[tool_router]
impl MailServer {
    /// `dir` is the directory of the session the server runs for.
    pub fn new(post: Post, dir: PathBuf) -> Self {
        Self { post, dir }
    }

    #[tool(
        description = "Send a message to another session of your hobby task. The result says per recipient what happened: `woken` (its turn had ended and it was prompted), `busy` (it gets the mail when its turn ends), `waits_on_user` or `drafting` (it gets the mail at its next prompt), `not_running` (it gets the mail when it starts). Kinds: `done` when your work is finished, `question` when you need an answer to go on, `answer` to reply, `turn` when it is the recipient's turn in the aspect queue, `fyi` otherwise. Mail is gone after a reboot, so record anything lasting in the notes."
    )]
    async fn mail_send(
        &self,
        Parameters(p): Parameters<SendParams>,
    ) -> Result<CallToolResult, McpError> {
        let this = self.clone();
        answer(move || {
            Ok(json!(
                this.post.send(&this.dir, p.to, p.kind, p.body, p.refs)?
            ))
        })
        .await
    }

    #[tool(
        description = "Read your unread session mail and mark it read. Mail also arrives by itself when a turn starts or ends."
    )]
    async fn mail_inbox(&self) -> Result<CallToolResult, McpError> {
        let this = self.clone();
        answer(move || {
            let seat = this
                .post
                .layout
                .seat_of(&this.dir)
                .ok_or(MailError::NoTask)?;
            Ok(json!(
                this.post.mailbox.inbox(&seat.task, &seat.name, true)?
            ))
        })
        .await
    }
}

async fn answer(
    work: impl FnOnce() -> Result<Value, MailError> + Send + 'static,
) -> Result<CallToolResult, McpError> {
    let result = tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| McpError::internal_error(e.to_string(), None))?;
    Ok(match result {
        Ok(value) => CallToolResult::success(vec![ContentBlock::text(value.to_string())]),
        Err(e) => CallToolResult::error(vec![ContentBlock::text(e.to_string())]),
    })
}

#[tool_handler]
impl ServerHandler for MailServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Mail between the agent sessions of one hobby task: its own session (`main`) and its aspects.",
        )
    }
}
