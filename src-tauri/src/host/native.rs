//! Linux itself: hermitbox runs on this machine, as the user preset for an ordinary user or the
//! root preset for root, whichever install.sh chose.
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
        command: super::cli_path(is_root(), &home),
        args: vec!["mcp".into()],
        env: vec![],
    }
}

/// Whether this process runs as root, read from its own /proc entry's owner.
fn is_root() -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata("/proc/self").is_ok_and(|m| m.uid() == 0)
    }
    #[cfg(not(unix))]
    {
        false
    }
}
