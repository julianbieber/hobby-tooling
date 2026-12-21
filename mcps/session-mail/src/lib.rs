//! Mail between the agent sessions of one hobby task: who a session is, the task's
//! mailbox, the delivery through hooks, and waking a session whose turn has ended.

pub mod hook;
pub mod layout;
pub mod mail;
pub mod post;
pub mod server;
pub mod wake;
pub mod watch;
