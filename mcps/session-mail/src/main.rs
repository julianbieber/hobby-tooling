//! The session-mail MCP server on stdio, for the session whose directory it is started in.

use std::error::Error;

use hobby_session_mail::{post::Post, server::MailServer};
use rmcp::{ServiceExt, transport::stdio};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let server = MailServer::new(Post::from_env()?, std::env::current_dir()?);
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}
