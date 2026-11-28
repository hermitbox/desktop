//! Windows: Linux in a WSL2 distribution of the app's own, `Hermitbox`, imported from the pinned
//! Ubuntu WSL image with `wsl --import` (per user, no administrator once WSL is present). It never
//! edits `.wslconfig`, which every distribution shares. Where WSL itself is missing, Windows asks
//! an administrator once to turn it on: the one step nothing else avoids.
use super::{HostError, McpServer, Progress, Report, io};
use crate::pins::{self, PINS};
use std::path::PathBuf;
use tokio::process::Command;

pub const DISTRIBUTION: &str = "Hermitbox";
/// The ordinary user hermitbox runs as inside the distribution.
pub const USER: &str = "hermitbox";

pub struct Wsl {
    data: PathBuf,
}

/// `/etc/wsl.conf`: our user by default, no systemd (the app is hermitbox's supervisor while it
/// runs, so the distribution's life follows the app's), and no Windows PATH inside.
pub const WSL_CONF: &str =
    "[boot]\nsystemd=false\n[user]\ndefault=hermitbox\n[interop]\nappendWindowsPath=false\n";

pub fn wsl_exe() -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("System32").join("wsl.exe")
}

fn wsl() -> Command {
    let mut command = Command::new(wsl_exe());
    // UTF-8 output instead of UTF-16 from wsl.exe's own messages.
    command.env("WSL_UTF8", "1");
    super::env::quiet(&mut command);
    command
}

async fn wsl_output(what: &str, args: &[&str]) -> Result<String, HostError> {
    let output = wsl().args(args).output().await.map_err(io(what))?;
    let text = String::from_utf8_lossy(&output.stdout).replace('\0', "");
    if output.status.success() {
        Ok(text)
    } else {
        Err(HostError::Command {
            what: what.into(),
            status: output.status.to_string(),
            output: format!(
                "{text}{}",
                String::from_utf8_lossy(&output.stderr).replace('\0', "")
            ),
        })
    }
}

impl Wsl {
    pub fn new(data: PathBuf) -> Self {
        Self { data }
    }

    async fn enable_wsl(&self, report: Report<'_>) -> Result<(), HostError> {
        report(Progress::new(
            "wsl",
            "Turning on Windows Subsystem for Linux. Windows asks an administrator to approve this once.",
        ));
        let mut command = Command::new("powershell.exe");
        command.args([
            "-NoProfile",
            "-Command",
            "Start-Process -FilePath wsl.exe -ArgumentList '--install','--no-distribution' -Verb RunAs -Wait",
        ]);
        super::env::quiet(&mut command);
        command.status().await.map_err(io("turning on WSL"))?;
        if wsl_output("checking WSL", &["--status"]).await.is_err() {
            return Err(HostError::Unavailable(
                "Windows Subsystem for Linux is not on yet. If Windows asked to restart, restart and open Hermitbox again.".into(),
            ));
        }
        Ok(())
    }

    async fn installed(&self) -> Result<bool, HostError> {
        let list = wsl_output("listing WSL distributions", &["--list", "--quiet"])
            .await
            .unwrap_or_default();
        Ok(list.lines().any(|l| l.trim() == DISTRIBUTION))
    }

    pub async fn prepare(&self, report: Report<'_>) -> Result<(), HostError> {
        if wsl_output("checking WSL", &["--status"]).await.is_err() {
            self.enable_wsl(report).await?;
        }
        if self.installed().await? {
            return Ok(());
        }
        let pin = PINS.wsl.here().ok_or_else(|| {
            HostError::Unavailable("no WSL image is pinned for this processor".into())
        })?;
        let image = self.data.join("ubuntu.wsl");
        pins::fetch(pin, &image, |done, total| {
            report(Progress {
                done: Some(done),
                total,
                ..Progress::new("download", "Downloading Ubuntu for WSL")
            })
        })
        .await?;
        report(Progress::new(
            "wsl",
            "Making the Hermitbox WSL distribution",
        ));
        let disk = self.data.join("wsl");
        std::fs::create_dir_all(&disk).map_err(io("making the distribution's directory"))?;
        let (disk, image) = (disk.display().to_string(), image.display().to_string());
        wsl_output(
            "importing the distribution",
            &["--import", DISTRIBUTION, &disk, &image, "--version", "2"],
        )
        .await?;
        let setup = format!(
            "set -eu; id -u {USER} >/dev/null 2>&1 || useradd --create-home --shell /bin/bash {USER}; printf '{conf}' > /etc/wsl.conf",
            conf = WSL_CONF.replace('\n', "\\n"),
        );
        wsl_output(
            "setting up the distribution",
            &["-d", DISTRIBUTION, "-u", "root", "-e", "sh", "-c", &setup],
        )
        .await?;
        wsl_output(
            "restarting the distribution",
            &["--terminate", DISTRIBUTION],
        )
        .await?;
        let _ = std::fs::remove_file(&image);
        Ok(())
    }

    pub fn shell(&self, script: &str) -> Command {
        let mut command = wsl();
        command.args([
            "-d",
            DISTRIBUTION,
            "-u",
            USER,
            "--cd",
            "~",
            "-e",
            "sh",
            "-c",
            script,
        ]);
        command
    }

    pub fn mcp_server(&self) -> McpServer {
        McpServer {
            command: wsl_exe().display().to_string(),
            // No shell and no quoting: the user and its home are the app's own, so the path is fixed.
            args: [
                "-d",
                DISTRIBUTION,
                "-u",
                USER,
                "--cd",
                "~",
                "-e",
                &format!("/home/{USER}/.local/bin/hermitbox"),
                "mcp",
            ]
            .map(String::from)
            .to_vec(),
            env: vec![],
        }
    }

    /// The app was hermitbox's supervisor: ending the distribution ends hermitbox with it.
    pub async fn shutdown(&self) {
        let _ = wsl_output("stopping the distribution", &["--terminate", DISTRIBUTION]).await;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_distribution_runs_as_an_ordinary_user_without_systemd() {
        assert!(super::WSL_CONF.contains("default=hermitbox"));
        assert!(super::WSL_CONF.contains("systemd=false"));
        assert!(!super::WSL_CONF.contains('\''));
    }
}
