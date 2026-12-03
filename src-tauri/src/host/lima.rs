//! macOS: Linux in a Lima VM (Apple's Virtualization framework, `vz`), kept apart from any Lima
//! the user runs themselves. The app downloads the pinned Lima release into its own data
//! directory, writes the instance's template, boots it, and forwards the API's port to this
//! machine's loopback. Lima is a separate program (Apache-2.0); nothing of it is linked.
use super::{HostError, McpServer, Progress, Removed, Report, io};
use crate::pins::{self, PINS};
use std::path::PathBuf;
use tokio::process::Command;

pub const INSTANCE: &str = "hermitbox";

pub struct Lima {
    data: PathBuf,
}

impl Lima {
    pub fn new(data: PathBuf) -> Self {
        Self { data }
    }

    /// The app's own `LIMA_HOME`, so `limactl list` in the user's shell never sees it. It sits in
    /// the home directory, not the app's data directory: Lima puts SSH sockets under it, and a Unix
    /// socket's path must stay under macOS's 104 bytes (`~/Library/Application Support/…` did not).
    pub fn home(&self) -> PathBuf {
        lima_home(&dirs::home_dir().unwrap_or_else(|| self.data.clone()))
    }

    fn dist(&self) -> PathBuf {
        self.data.join(format!("lima-{}", PINS.lima.version))
    }

    pub fn limactl(&self) -> PathBuf {
        self.dist().join("bin").join("limactl")
    }

    fn command(&self) -> Command {
        let mut command = Command::new(self.limactl());
        command.env("LIMA_HOME", self.home());
        command
    }

    async fn install_lima(&self, report: Report<'_>) -> Result<(), HostError> {
        if self.limactl().exists() {
            return Ok(());
        }
        let pin = match std::env::consts::ARCH {
            "aarch64" => &PINS.lima.darwin_aarch64,
            _ => &PINS.lima.darwin_x86_64,
        };
        let archive = self.data.join(format!("lima-{}.tar.gz", PINS.lima.version));
        pins::fetch(pin, &archive, |done, total| {
            report(Progress {
                done: Some(done),
                total,
                ..Progress::new(
                    "download",
                    format!("Downloading Lima {}", PINS.lima.version),
                )
            })
        })
        .await?;
        let unpacked = self.dist().with_extension("partial");
        let _ = std::fs::remove_dir_all(&unpacked);
        std::fs::create_dir_all(&unpacked).map_err(io("making Lima's directory"))?;
        let status = Command::new("tar")
            .arg("-xzf")
            .arg(&archive)
            .arg("-C")
            .arg(&unpacked)
            .status()
            .await
            .map_err(io("unpacking Lima"))?;
        if !status.success() {
            return Err(HostError::Unavailable(format!(
                "tar could not unpack {}",
                archive.display()
            )));
        }
        std::fs::rename(&unpacked, self.dist()).map_err(io("placing Lima"))?;
        let _ = std::fs::remove_file(&archive);
        Ok(())
    }

    async fn status(&self) -> Result<Option<String>, HostError> {
        let output = self
            .command()
            .args(["list", "--format", "{{.Status}}", INSTANCE])
            .output()
            .await
            .map_err(io("limactl list"))?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        Ok(if output.status.success() && !text.is_empty() {
            Some(text)
        } else {
            None
        })
    }

    /// Deletes the app's VM (hermitbox and every sandbox are inside it) and its `LIMA_HOME`.
    pub async fn remove(&self, report: Report<'_>) -> Result<Removed, HostError> {
        let mut done = Removed::default();
        if self.limactl().exists() && self.status().await?.is_some() {
            report(Progress::new(
                "layer",
                "Deleting the Linux VM, with hermitbox and its sandboxes",
            ));
            let output = self
                .command()
                .args(["delete", "--force", INSTANCE])
                .output()
                .await
                .map_err(io("limactl delete"))?;
            if !output.status.success() {
                return Err(HostError::Command {
                    what: "deleting the Linux VM".into(),
                    status: output.status.to_string(),
                    output: String::from_utf8_lossy(&output.stderr).into_owned(),
                });
            }
            done.removed
                .push("the Linux VM, with hermitbox, its sandboxes and data".into());
        }
        let home = self.home();
        if home.exists() {
            std::fs::remove_dir_all(&home).map_err(io("removing the VM's folder"))?;
            done.removed.push(home.display().to_string());
        }
        Ok(done)
    }

    pub async fn prepare(&self, report: Report<'_>) -> Result<(), HostError> {
        self.install_lima(report).await?;
        crate::make_dirs(&self.home(), 0o700).map_err(io("making LIMA_HOME"))?;
        let status = self.status().await?;
        if status.as_deref() == Some("Running") {
            return Ok(());
        }
        let mut start = self.command();
        start.args(["start", "--tty=false"]);
        if status.is_none() {
            let template = self.data.join("hermitbox.yaml");
            std::fs::write(&template, template_yaml()?).map_err(io("writing the VM template"))?;
            start.arg(format!("--name={INSTANCE}")).arg(&template);
            report(Progress::new(
                "vm",
                "Making the Linux VM (the first time downloads Ubuntu, about 600 MB)",
            ));
        } else {
            start.arg(INSTANCE);
            report(Progress::new("vm", "Starting the Linux VM"));
        }
        let output = start.output().await.map_err(io("limactl start"))?;
        if !output.status.success() {
            let tail = std::fs::read_to_string(self.home().join(INSTANCE).join("ha.stderr.log"))
                .unwrap_or_default();
            return Err(HostError::Command {
                what: "starting the Linux VM".into(),
                status: output.status.to_string(),
                output: format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&output.stderr),
                    tail.lines().rev().take(20).collect::<Vec<_>>().join("\n")
                ),
            });
        }
        Ok(())
    }

    pub fn shell(&self, script: &str) -> Command {
        let mut command = self.command();
        command.args(["shell", "--workdir", "/", INSTANCE, "sh", "-c", script]);
        command
    }

    pub fn mcp_server(&self) -> McpServer {
        McpServer {
            command: self.limactl().display().to_string(),
            args: [
                "shell",
                "--workdir",
                "/",
                INSTANCE,
                "sh",
                "-c",
                &format!("exec {} mcp", super::HERMITBOX),
            ]
            .map(String::from)
            .to_vec(),
            env: vec![("LIMA_HOME".into(), self.home().display().to_string())],
        }
    }
}

pub fn lima_home(home: &std::path::Path) -> PathBuf {
    home.join(".hermitbox-lima")
}

/// The longest socket Lima makes for the instance: `<LIMA_HOME>/<instance>/ssh.sock.<16 digits>`.
pub fn longest_socket(lima_home: &std::path::Path) -> usize {
    lima_home
        .join(INSTANCE)
        .join("ssh.sock.1234567890123456")
        .as_os_str()
        .len()
}

/// The instance: our pinned Ubuntu image, no home-directory mount (a mount is the user's choice
/// for a project), no container engine of Lima's own, and only the API's ports forwarded.
pub fn template_yaml() -> Result<String, HostError> {
    let arch = match std::env::consts::ARCH {
        "aarch64" => "aarch64",
        _ => "x86_64",
    };
    let image = PINS
        .guest
        .here()
        .ok_or_else(|| HostError::Unavailable(format!("no guest image is pinned for {arch}")))?;
    Ok(format!(
        "# Written by Hermitbox Desktop; it rewrites this file for a new instance.\n\
         vmType: vz\n\
         os: Linux\n\
         arch: {arch}\n\
         images:\n\
         - location: \"{url}\"\n  arch: {arch}\n  digest: \"sha256:{sha}\"\n\
         memory: 4GiB\n\
         disk: 64GiB\n\
         mounts: []\n\
         containerd:\n  system: false\n  user: false\n\
         portForwards:\n\
         - guestIP: 127.0.0.1\n  guestPortRange: [7331, 7350]\n  hostIP: 127.0.0.1\n\
         - guestIP: 0.0.0.0\n  guestPortRange: [1, 65535]\n  ignore: true\n\
         - guestIP: 127.0.0.1\n  guestPortRange: [1, 65535]\n  ignore: true\n\
         # hermitbox's systemd user service keeps running after the shell that started it ends.\n\
         provision:\n\
         - mode: system\n  script: |\n    #!/bin/sh\n    loginctl enable-linger \"$LIMA_CIDATA_USER\"\n",
        url = image.url,
        sha = image.sha256,
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn sockets_fit_macos_path_limit_for_long_user_names() {
        // UNIX_PATH_MAX on macOS is 104 bytes including the terminating NUL.
        let home = std::path::Path::new("/Users").join("a".repeat(32));
        assert!(super::longest_socket(&super::lima_home(&home)) < 104);
    }

    #[test]
    fn the_template_pins_its_image_and_forwards_only_the_api() {
        let yaml = super::template_yaml().unwrap();
        assert!(yaml.contains("digest: \"sha256:"));
        assert!(yaml.contains("vmType: vz"));
        assert!(yaml.contains("mounts: []"));
        let api = yaml.find("[7331, 7350]").unwrap();
        let ignore = yaml.find("ignore: true").unwrap();
        assert!(api < ignore, "Lima takes the first matching rule");
    }
}
