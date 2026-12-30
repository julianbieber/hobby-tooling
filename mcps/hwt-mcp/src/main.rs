//! The task tooling MCP server on stdio, for the session whose directory it is started in.

use std::error::Error;

use hobby_hwt_mcp::{command::Runner, server::HwtServer};
use rmcp::{ServiceExt, transport::stdio};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let server = HwtServer::new(Runner::from_env()?);
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}
