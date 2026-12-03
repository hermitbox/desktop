//! Windows: Linux in a WSL2 distribution of the app's own, `Hermitbox`, imported from the pinned
//! Ubuntu WSL image with `wsl --import` (per user, no administrator once WSL is present). It never
//! edits `.wslconfig`, which every distribution shares. Before importing it asks `virt` whether this
//! PC can run a WSL2 virtual machine: what is missing and the app can turn on, Windows asks an
//! administrator once to approve; a restart is asked for, and the app opens again after it (a
//! per-user RunOnce entry) to carry on; what only the person can change is said plainly.
use super::virt::{self, Asked, Enabled, Facts, Step, Verdict};
use super::{Blocked, HostError, McpServer, Progress, Removed, Report, io};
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

/// What an uninstall leaves on Windows, and how to remove it.
pub const WINDOWS_FEATURES_STAY: &str = "Windows Subsystem for Linux and Virtual Machine Platform stay on: Windows and other programs use them too. To turn them off, untick both in Turn Windows features on or off and restart; wsl --uninstall, as an administrator, removes WSL itself.";

/// The per-user key Windows reads once at the next sign-in, and the app's value in it.
pub const RUN_ONCE: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce";
pub const RUN_ONCE_VALUE: &str = "Hermitbox";

/// Windows must restart to finish what was turned on; the app opens again afterwards.
pub fn restart() -> Blocked {
    Blocked {
        action: "restart",
        title: "Windows needs a restart to finish turning on Linux.".into(),
        detail: "Windows turned on what Hermitbox's Linux (WSL2) needs, and it takes effect after a restart. Hermitbox opens again after the restart and carries on where it stopped.".into(),
        off: Some(virt::TIERS_OFF.into()),
        said: None,
    }
}

/// The administrator prompt was declined, or its changes didn't apply.
fn declined(steps: &[Step]) -> Blocked {
    let names: Vec<_> = steps.iter().map(|s| s.describe()).collect();
    Blocked {
        action: "retry",
        title: format!("{} is still off.", names.join(" and ")),
        detail: "Hermitbox needs an administrator to approve turning it on, once. Try again and choose Yes when Windows asks.".into(),
        off: Some(virt::TIERS_OFF.into()),
        said: None,
    }
}

/// What only the person can change, said plainly.
fn blocked(verdict: &Verdict) -> Blocked {
    let (title, detail) = match verdict {
        Verdict::Firmware => (
            "Turn on virtualization in your PC's firmware.".to_string(),
            "WSL2 runs Linux in a small virtual machine, and this PC's processor has virtualization turned off. Restart into your PC's firmware settings (often F2, F10, Del or Esc at start-up, or Settings > System > Recovery > Advanced start-up > UEFI Firmware Settings), turn on Intel Virtualization Technology (VT-x) or AMD SVM, save, and open Hermitbox again.".to_string(),
        ),
        Verdict::Nested => (
            "This Windows runs in a virtual machine without nested virtualization.".to_string(),
            "WSL2 needs to start its own small virtual machine, and the host running this Windows doesn't allow it. Turn on nested virtualization for this virtual machine in its host (in Hyper-V: Set-VMProcessor -VMName <name> -ExposeVirtualizationExtensions $true, with the machine off), or run Hermitbox on a PC directly.".to_string(),
        ),
        Verdict::DidNotTake(steps) => {
            let names: Vec<_> = steps.iter().map(|s| s.describe()).collect();
            (
                format!("{} is still off after the restart.", names.join(" and ")),
                "Windows didn't keep the change. Check that virtualization is on in your PC's firmware (Intel VT-x or AMD SVM), then try again; on Windows 10 or 11 Home, Settings > Apps > Optional features > More Windows features must list Virtual Machine Platform.".to_string(),
            )
        }
        _ => (
            "Windows can't run WSL2 here yet.".to_string(),
            "Try again.".to_string(),
        ),
    };
    Blocked {
        action: if matches!(verdict, Verdict::DidNotTake(_)) {
            "retry"
        } else {
            "none"
        },
        title,
        detail,
        off: Some(virt::TIERS_OFF.into()),
        said: None,
    }
}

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

    /// What Windows says about virtualization now (`virt::PROBE`), with WSL's own answer.
    pub async fn facts(&self) -> Facts {
        let mut command = Command::new("powershell.exe");
        command.args(["-NoProfile", "-NonInteractive", "-Command", virt::PROBE]);
        super::env::quiet(&mut command);
        let mut facts: Facts = match command.output().await {
            Ok(o) => serde_json::from_slice(&o.stdout).unwrap_or_default(),
            Err(_) => Facts::default(),
        };
        facts.wsl = wsl_output("checking WSL", &["--status"]).await.is_ok();
        facts
    }

    fn asked_path(&self) -> PathBuf {
        self.data.join("restart.json")
    }

    fn asked(&self) -> Option<Asked> {
        serde_json::from_slice(&std::fs::read(self.asked_path()).ok()?).ok()
    }

    /// Turns `steps` on with one administrator prompt, and says whether an administrator approved
    /// it (`Start-Process -Verb RunAs` fails when the prompt is declined). Declining it is not an
    /// error here: the probe that follows says what is still off.
    async fn enable(&self, steps: &[Step], report: Report<'_>) -> Result<bool, HostError> {
        let names: Vec<_> = steps.iter().map(|s| s.describe()).collect();
        report(Progress::new(
            "wsl",
            format!(
                "Turning on {}. Windows asks an administrator to approve this once.",
                names.join(" and ")
            ),
        ));
        let encoded = super::env::encode_powershell(&virt::elevated_script(steps));
        let mut command = Command::new("powershell.exe");
        command.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!(
                "try {{ Start-Process -FilePath powershell.exe -Verb RunAs -Wait -WindowStyle Hidden -ErrorAction Stop -ArgumentList '-NoProfile','-NonInteractive','-EncodedCommand','{encoded}'; exit 0 }} catch {{ exit 1 }}"
            ),
        ]);
        super::env::quiet(&mut command);
        let status = command
            .status()
            .await
            .map_err(io("asking an administrator"))?;
        Ok(status.success())
    }

    /// Remembers that a restart was asked for, and has Windows open the app once after it.
    fn ask_restart(&self, steps: Vec<Step>, facts: &Facts) {
        let asked = Asked {
            steps,
            boot: facts.boot.clone(),
        };
        if let Ok(json) = serde_json::to_vec(&asked) {
            let _ = std::fs::write(self.asked_path(), json);
        }
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new("reg.exe")
                .args([
                    "add",
                    RUN_ONCE,
                    "/v",
                    RUN_ONCE_VALUE,
                    "/t",
                    "REG_SZ",
                    "/d",
                    &format!("\"{}\"", exe.display()),
                    "/f",
                ])
                .output();
        }
    }

    fn restarted(&self) {
        let _ = std::fs::remove_file(self.asked_path());
        let _ = std::process::Command::new("reg.exe")
            .args(["delete", RUN_ONCE, "/v", RUN_ONCE_VALUE, "/f"])
            .output();
    }

    /// Whether this PC can run the distribution now; enables what it can, once, and otherwise
    /// says what stands in the way.
    async fn ready(&self, report: Report<'_>) -> Result<(), HostError> {
        report(Progress::new("wsl", "Checking that Windows can run WSL2"));
        let mut facts = self.facts().await;
        let asked = self.asked();
        let mut verdict = virt::diagnose(&facts, asked.as_ref());
        if let Verdict::Enable(steps) = &verdict {
            let steps = steps.clone();
            let approved = self.enable(&steps, report).await?;
            facts = self.facts().await;
            verdict = match virt::after_enabling(&steps, &virt::diagnose(&facts, None), approved) {
                Enabled::Ready => Verdict::Ready,
                Enabled::Declined(still) => return Err(HostError::Blocked(declined(&still))),
                Enabled::Restart => {
                    self.ask_restart(steps, &facts);
                    Verdict::Restart
                }
            };
        }
        match verdict {
            // The restart record stays until the distribution works: a failure after a restart
            // must not ask for another one (`failed`).
            Verdict::Ready => Ok(()),
            Verdict::Restart => {
                // Read again: the record the enabling just wrote keeps the steps it took, which
                // tell a change that didn't take after the restart (`DidNotTake`).
                if self.asked().is_none() {
                    self.ask_restart(vec![], &facts);
                }
                Err(HostError::Blocked(restart()))
            }
            other => Err(HostError::Blocked(blocked(&other))),
        }
    }

    async fn installed(&self) -> Result<bool, HostError> {
        let list = wsl_output("listing WSL distributions", &["--list", "--quiet"])
            .await
            .unwrap_or_default();
        Ok(list.lines().any(|l| l.trim() == DISTRIBUTION))
    }

    pub async fn prepare(&self, report: Report<'_>) -> Result<(), HostError> {
        if self.installed().await? {
            // Already made: it starts, or Windows lost what it needs (a firmware change, say).
            if let Err(e) = wsl_output(
                "starting the distribution",
                &["-d", DISTRIBUTION, "-u", "root", "-e", "true"],
            )
            .await
            {
                return Err(self
                    .failed("start the Hermitbox WSL distribution", e, report)
                    .await);
            }
            self.restarted();
            return Ok(());
        }
        self.ready(report).await?;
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
        if let Err(e) = wsl_output(
            "importing the distribution",
            &["--import", DISTRIBUTION, &disk, &image, "--version", "2"],
        )
        .await
        {
            return Err(self
                .failed("make the Hermitbox WSL distribution", e, report)
                .await);
        }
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
        self.restarted();
        Ok(())
    }

    /// A WSL failure in plain words. WSL saying Windows hasn't finished turning on what it needs
    /// asks for a restart, once: after that restart, the probe and then plain words follow, with
    /// WSL's own words kept aside.
    async fn failed(&self, what: &str, error: HostError, report: Report<'_>) -> HostError {
        let facts = self.facts().await;
        let restarted = self.asked().is_some_and(|a| a.boot != facts.boot);
        if virt::wants_restart(&error.to_string()) && !restarted {
            self.ask_restart(vec![], &facts);
            return HostError::Blocked(Blocked {
                said: Some(error.to_string()),
                ..restart()
            });
        }
        if let Err(blocked) = self.ready(report).await {
            return blocked;
        }
        self.unexplained(what, error)
    }

    /// A WSL failure the probe can't explain, in plain words, with WSL's own words kept aside.
    fn unexplained(&self, what: &str, error: HostError) -> HostError {
        HostError::Blocked(Blocked {
            action: "retry",
            title: format!("Windows could not {what}."),
            detail: "Windows Subsystem for Linux refused, though this PC looks able to run it. Restart Windows and try again; if it fails the same way, update WSL (wsl --update in a terminal).".into(),
            off: Some(virt::TIERS_OFF.into()),
            said: Some(error.to_string()),
        })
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

    /// Unregisters the distribution (its disk, with hermitbox and every sandbox, goes with it) and
    /// the restart entry. The Windows features stay: Windows and other programs share them.
    pub async fn remove(&self, report: Report<'_>) -> Result<Removed, HostError> {
        let mut done = Removed::default();
        if self.installed().await? {
            report(Progress::new(
                "layer",
                "Removing the Hermitbox WSL distribution, with hermitbox and its sandboxes",
            ));
            wsl_output("removing the distribution", &["--unregister", DISTRIBUTION]).await?;
            done.removed.push(
                "the Hermitbox WSL distribution, with hermitbox, its sandboxes and data".into(),
            );
        }
        self.restarted();
        done.left.push(WINDOWS_FEATURES_STAY.into());
        Ok(done)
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
