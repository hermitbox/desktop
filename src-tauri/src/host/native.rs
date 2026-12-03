//! Linux itself: hermitbox runs on this machine, as the user preset for an ordinary user or the
//! root preset for root, whichever install.sh chose.
use super::{HostError, Layer, McpServer, Progress, Removed, Report};
use tokio::process::Command;

pub struct Native;

pub fn shell(script: &str) -> Command {
    let mut command = Command::new("sh");
    command.arg("-c").arg(script);
    command
}

/// hermitbox's own purge (`hermitbox down --purge`), for the user preset this app installs; a
/// root installation serves more than this app, so it stays, and the outcome says so.
pub async fn remove(layer: &Layer, report: Report<'_>) -> Result<Removed, HostError> {
    let mut done = Removed::default();
    if is_root() {
        done.left.push("hermitbox's server installation (root) stays: it serves more than this app. hermitbox's documentation says how to remove a server.".into());
        return Ok(done);
    }
    let cli = super::cli_path(false, &std::env::var("HOME").unwrap_or_default());
    if !std::path::Path::new(&cli).exists() {
        return Ok(done);
    }
    report(Progress::new(
        "layer",
        "Removing hermitbox, its sandboxes and data (hermitbox down --purge)",
    ));
    super::run(
        layer,
        "hermitbox down --purge",
        // The shared expression quotes the home directory, whatever it holds (an apostrophe).
        &format!("exec {} down --purge", super::HERMITBOX),
    )
    .await?;
    done.removed
        .push("hermitbox, with its sandboxes, data, service and command".into());
    Ok(done)
}

pub fn mcp_server() -> McpServer {
    let home = std::env::var("HOME").unwrap_or_default();
    McpServer {
        command: super::cli_path(is_root(), &home),
        args: vec!["mcp".into()],
        env: vec![],
    }
}

/// Whether the app downloads hermitbox's release for it. As root, hermitbox takes its server
/// preset, which installs more of the release than the host bundle and downloads it itself.
pub fn takes_bundle() -> bool {
    !is_root()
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
