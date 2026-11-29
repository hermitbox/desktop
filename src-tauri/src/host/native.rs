//! Linux itself: hermitbox runs on this machine as the user preset, as an ordinary user.
use super::McpServer;
use tokio::process::Command;

pub struct Native;

pub fn shell(script: &str) -> Command {
    let mut command = Command::new("sh");
    command.arg("-c").arg(script);
    command
}

pub fn mcp_server() -> McpServer {
    let home = std::env::var("HOME").unwrap_or_default();
    McpServer {
        command: format!("{home}/.local/bin/hermitbox"),
        args: vec!["mcp".into()],
        env: vec![],
    }
}
