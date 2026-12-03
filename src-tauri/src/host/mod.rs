//! Gets hermitbox running on this machine and hands back how to reach its API. One flow for every
//! platform, over a `Layer` that says where Linux is: this machine itself (`native`), a Lima VM on
//! macOS (`lima`) or a WSL2 distribution on Windows (`wsl`). The flow runs the published installer
//! and `hermitbox up`, exactly as `curl -fsSL https://hbx.sh | sh` does, and adds no second way of
//! installing or starting hermitbox. Not for talking to the API: that is `api`.
//!
//! Parts (`host/`): `native.rs`, `lima.rs`, `wsl.rs`, `virt.rs`, `release.rs`, `env.rs`.
pub mod env;
pub mod lima;
pub mod native;
pub mod release;
pub mod virt;
pub mod wsl;

use crate::pins::PINS;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::process::{Child, Command};

/// What the window shows while hermitbox comes up.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub step: &'static str,
    pub detail: String,
    pub done: Option<u64>,
    pub total: Option<u64>,
}

impl Progress {
    pub fn new(step: &'static str, detail: impl Into<String>) -> Self {
        Self {
            step,
            detail: detail.into(),
            done: None,
            total: None,
        }
    }
}

pub type Report<'a> = &'a (dyn Fn(Progress) + Send + Sync);

/// The saved credentials every installer writes and the CLI reads (`client.json`).
#[derive(Deserialize, Clone)]
pub struct Connection {
    pub url: String,
    pub key: String,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connection")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// How an MCP client starts `hermitbox mcp` on this machine.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct McpServer {
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("{0}")]
    Fetch(#[from] crate::pins::FetchError),
    #[error("{what}: {source}")]
    Io {
        what: String,
        source: std::io::Error,
    },
    #[error("{what} failed ({status}): {output}")]
    Command {
        what: String,
        status: String,
        output: String,
    },
    #[error("{0}")]
    Unavailable(String),
    #[error("{0}")]
    Blocked(Blocked),
}

/// Something only a restart or the person can clear, in plain words for the window: never a
/// tool's raw error as the message (that goes in `said`, shown on request).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Blocked {
    /// What the window offers: `restart` (Restart now), `retry` (Try again) or `none`.
    pub action: &'static str,
    pub title: String,
    pub detail: String,
    /// What is off meanwhile, and why.
    pub off: Option<String>,
    /// What the tool itself printed, for the log and the details.
    pub said: Option<String>,
}

impl std::fmt::Display for Blocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.title, self.detail)
    }
}

impl HostError {
    /// What the window shows: a `Blocked` as it is, anything else as a retry with its words.
    pub fn for_window(&self) -> serde_json::Value {
        match self {
            HostError::Blocked(b) => serde_json::to_value(b).unwrap_or_default(),
            other => serde_json::json!({
                "action": "retry",
                "title": "hermitbox could not start on this machine.",
                "detail": "",
                "off": null,
                "said": other.to_string(),
            }),
        }
    }
}

pub fn io(what: impl Into<String>) -> impl FnOnce(std::io::Error) -> HostError {
    let what = what.into();
    move |source| HostError::Io { what, source }
}

/// Where Linux runs for this machine.
pub enum Layer {
    Native(native::Native),
    Lima(lima::Lima),
    Wsl(wsl::Wsl),
}

impl Layer {
    /// The layer for the platform this build runs on.
    pub fn for_this_machine(data: PathBuf) -> Self {
        if cfg!(target_os = "macos") {
            Layer::Lima(lima::Lima::new(data))
        } else if cfg!(target_os = "windows") {
            Layer::Wsl(wsl::Wsl::new(data))
        } else {
            Layer::Native(native::Native)
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Layer::Native(_) => "native",
            Layer::Lima(_) => "lima",
            Layer::Wsl(_) => "wsl",
        }
    }

    /// Makes Linux ready to run a command in: nothing natively, a booted VM or distribution
    /// elsewhere.
    pub async fn prepare(&self, report: Report<'_>) -> Result<(), HostError> {
        match self {
            Layer::Native(_) => Ok(()),
            Layer::Lima(l) => l.prepare(report).await,
            Layer::Wsl(w) => w.prepare(report).await,
        }
    }

    /// `sh -c script` as the ordinary user that owns this machine's hermitbox, with its HOME.
    pub fn shell(&self, script: &str) -> Command {
        let mut command = match self {
            Layer::Native(_) => native::shell(script),
            Layer::Lima(l) => l.shell(script),
            Layer::Wsl(w) => w.shell(script),
        };
        env::quiet(&mut command);
        command
    }

    pub fn mcp_server(&self) -> McpServer {
        match self {
            Layer::Native(_) => native::mcp_server(),
            Layer::Lima(l) => l.mcp_server(),
            Layer::Wsl(w) => w.mcp_server(),
        }
    }

    /// Whether hermitbox here installs from the release the app downloads (`--from-dir`).
    pub fn takes_bundle(&self) -> bool {
        match self {
            Layer::Native(_) => native::takes_bundle(),
            Layer::Lima(_) | Layer::Wsl(_) => true,
        }
    }

    /// Removes hermitbox from this layer with its sandboxes and data, and the layer itself where
    /// the app made it (the Lima VM, the WSL distribution): what was removed, and what was left
    /// with how to remove it.
    pub async fn remove(&self, report: Report<'_>) -> Result<Removed, HostError> {
        match self {
            Layer::Native(_) => native::remove(self, report).await,
            Layer::Lima(l) => l.remove(report).await,
            Layer::Wsl(w) => w.remove(report).await,
        }
    }

    /// Ends what the app itself started when the app quits.
    pub async fn shutdown(&self) {
        if let Layer::Wsl(w) = self {
            w.shutdown().await;
        }
    }
}

/// What a removal did, in words for the person.
#[derive(Serialize, Default, Debug)]
pub struct Removed {
    pub removed: Vec<String>,
    /// What stays, each with how to remove it.
    pub left: Vec<String>,
}

/// Where install.sh puts the CLI (its `destination`): the root preset in /usr/local/bin, every
/// other user's in ~/.local/bin.
pub const ROOT_CLI: &str = "/usr/local/bin/hermitbox";
pub const USER_CLI: &str = ".local/bin/hermitbox";

/// The command each layer's shell runs for `hermitbox`: install.sh's choice, made the same way.
pub const HERMITBOX: &str = "\"$(if [ \"$(id -u)\" = 0 ]; then echo /usr/local/bin/hermitbox; else echo \"$HOME/.local/bin/hermitbox\"; fi)\"";

/// The CLI's path for a user, as install.sh chooses it.
pub fn cli_path(root: bool, home: &str) -> String {
    if root {
        ROOT_CLI.into()
    } else {
        format!("{home}/{USER_CLI}")
    }
}

/// Runs `script` and returns its standard output, or the failure with what it printed.
pub async fn run(layer: &Layer, what: &str, script: &str) -> Result<String, HostError> {
    let output = layer.shell(script).output().await.map_err(io(what))?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        Ok(text)
    } else {
        Err(HostError::Command {
            what: what.into(),
            status: output.status.to_string(),
            output: format!("{text}{}", String::from_utf8_lossy(&output.stderr))
                .trim()
                .chars()
                .take(4000)
                .collect(),
        })
    }
}

/// The installer's own steps, from the pinned copy of the release's `install.sh`, without its
/// final `hermitbox up` (the app runs that itself, so it can be its supervisor where needed).
pub fn install_script() -> Result<String, HostError> {
    let pin = &PINS.hermitbox;
    if pin.installer_sha256.len() != 64 {
        return Err(HostError::Unavailable(format!(
            "This build has no installer digest for hermitbox {}; it cannot install hermitbox.",
            pin.version
        )));
    }
    Ok(format!(
        "set -eu\n\
         t=$(mktemp -d)\n\
         trap 'rm -rf \"$t\"' EXIT\n\
         curl --proto '=https' --retry 5 --retry-all-errors --connect-timeout 15 -fsSL -o \"$t/install.sh\" '{url}'\n\
         printf '%s  %s\\n' '{sha}' \"$t/install.sh\" | sha256sum -c - >/dev/null\n\
         HERMITBOX_NO_UP=1 sh \"$t/install.sh\"\n",
        url = pin.installer,
        sha = pin.installer_sha256,
    ))
}

/// hermitbox is running and answers with these credentials.
pub async fn healthy(connection: &Connection) -> bool {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build();
    let Ok(client) = client else { return false };
    let answer = client
        .get(format!(
            "{}/v1/project",
            connection.url.trim_end_matches('/')
        ))
        .bearer_auth(&connection.key)
        .send()
        .await;
    matches!(answer, Ok(r) if r.status().is_success())
}

async fn saved_credentials(layer: &Layer) -> Option<Connection> {
    let text = run(
        layer,
        "reading the saved credentials",
        "f=\"${HERMITBOX_CONFIG:-${XDG_CONFIG_HOME:-$HOME/.config}/hermitbox/client.json}\"; [ -f \"$f\" ] || f=\"$HOME/.config/hermitbox/client.json\"; cat \"$f\" 2>/dev/null || true",
    )
    .await
    .ok()?;
    serde_json::from_str(text.trim()).ok()
}

/// The app's data folder, which holds the log `ensure` is given.
fn data_of(log: &std::path::Path) -> PathBuf {
    log.parent().map(PathBuf::from).unwrap_or_default()
}

/// What `ensure` leaves running.
pub struct Running {
    pub connection: Connection,
    /// The foreground `hermitbox up` where no service manager keeps hermitbox up; the app is its
    /// supervisor while it runs.
    pub supervisor: Option<Child>,
    pub installed_now: bool,
}

/// Installs hermitbox where it is missing or older than this build's pin, starts it where it isn't
/// running, and waits until its API answers.
pub async fn ensure(layer: &Layer, log: PathBuf, report: Report<'_>) -> Result<Running, HostError> {
    let version = &PINS.hermitbox.version;
    report(Progress::new(
        "prepare",
        format!("Getting Linux ready ({})", layer.name()),
    ));
    layer.prepare(report).await?;
    report(Progress::new("check", "Looking for hermitbox"));
    let installed = run(
        layer,
        "checking hermitbox",
        &format!("{HERMITBOX} --version 2>/dev/null || true"),
    )
    .await?;
    let mut installed_now = false;
    // An older hermitbox here is upgraded, not merely reinstalled: `hermitbox up` keeps the bundle
    // it already has, and only `hermitbox upgrade` stages the new one, stops the old and starts it.
    let upgrading = !installed.trim().is_empty() && !installed.contains(version.as_str());
    if !installed.contains(version.as_str()) {
        report(Progress::new(
            "install",
            format!("Installing hermitbox {version}"),
        ));
        run(layer, "installing hermitbox", &install_script()?).await?;
        installed_now = true;
    }
    let saved = if upgrading {
        None
    } else {
        saved_credentials(layer).await
    };
    if let Some(connection) = &saved
        && healthy(connection).await
    {
        report(Progress::new("ready", "hermitbox is running"));
        return Ok(Running {
            connection: connection.clone(),
            supervisor: None,
            installed_now,
        });
    }
    // A first `up` and every `upgrade` install the host bundle: the app downloads it with its own
    // downloader (progress, resume), and hermitbox installs from that folder. A stopped hermitbox
    // that is already installed starts from the bundle it kept. As root on Linux, hermitbox's
    // server preset downloads its own release.
    let release = if (upgrading || saved.is_none()) && layer.takes_bundle() {
        let dir = release::dir(&data_of(&log));
        release::fetch(&dir, report).await?;
        let word = release::stage(layer, &dir, report).await?;
        Some((dir, word))
    } else {
        None
    };
    let from = release
        .as_ref()
        .map(|(_, word)| format!(" --from-dir {word}"))
        .unwrap_or_default();
    let verb = if upgrading { "upgrade" } else { "up" };
    report(Progress::new(
        "start",
        if upgrading {
            format!("Upgrading hermitbox to {version}")
        } else {
            "Starting hermitbox".into()
        },
    ));
    let out = std::fs::File::create(&log).map_err(io("creating the log"))?;
    let err = out.try_clone().map_err(io("creating the log"))?;
    let mut command = layer.shell(&format!("exec {HERMITBOX} {verb}{from} </dev/null"));
    command
        .stdout(out)
        .stderr(err)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(false);
    let mut child = command.spawn().map_err(io("starting hermitbox up"))?;
    let started = Instant::now();
    let mut exited = None;
    // While upgrading, the old hermitbox answers until the upgrade stops it: the new one counts as
    // ready only once the old was seen gone, or the upgrade itself has finished.
    let mut old_gone = !upgrading;
    while started.elapsed() < Duration::from_secs(600) {
        if exited.is_none()
            && let Some(status) = child.try_wait().map_err(io("watching hermitbox up"))?
        {
            if !status.success() {
                let tail = std::fs::read_to_string(&log).unwrap_or_default();
                let tail: String = tail
                    .lines()
                    .rev()
                    .take(30)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join("\n");
                return Err(HostError::Command {
                    what: format!("hermitbox {verb}"),
                    status: status.to_string(),
                    output: tail,
                });
            }
            exited = Some(status);
        }
        let answering = match saved_credentials(layer).await {
            Some(connection) if healthy(&connection).await => Some(connection),
            _ => None,
        };
        if answering.is_none() {
            old_gone = true;
        }
        if let Some(connection) = answering
            && (old_gone || exited.is_some())
        {
            if let Some((dir, _)) = &release {
                release::clean(layer, dir).await;
            }
            report(Progress::new("ready", "hermitbox is running"));
            let supervisor = if exited.is_some() { None } else { Some(child) };
            return Ok(Running {
                connection,
                supervisor,
                installed_now,
            });
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Err(HostError::Unavailable(format!(
        "hermitbox did not answer within 10 minutes of hermitbox {verb}"
    )))
}

/// Asks hermitbox what this machine can do (`hermitbox doctor --json`).
pub async fn doctor(layer: &Layer) -> Result<serde_json::Value, HostError> {
    let text = run(
        layer,
        "hermitbox doctor",
        &format!("{HERMITBOX} doctor --json"),
    )
    .await?;
    serde_json::from_str(&text).map_err(|e| {
        HostError::Unavailable(format!("hermitbox doctor --json printed no JSON: {e}"))
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_cli_is_where_install_sh_puts_it() {
        assert_eq!(super::cli_path(true, "/root"), "/usr/local/bin/hermitbox");
        assert_eq!(
            super::cli_path(false, "/home/a"),
            "/home/a/.local/bin/hermitbox"
        );
        let pick = |uid: &str| {
            let script = super::HERMITBOX.replace("$(id -u)", uid);
            let out = std::process::Command::new("sh")
                .arg("-c")
                .arg(format!("printf %s {script}"))
                .env("HOME", "/home/a")
                .output()
                .unwrap();
            String::from_utf8(out.stdout).unwrap()
        };
        assert_eq!(pick("0"), super::cli_path(true, "/home/a"));
        assert_eq!(pick("1000"), super::cli_path(false, "/home/a"));
    }

    use super::*;

    #[test]
    fn the_install_script_checks_the_pinned_digest_before_running() {
        match install_script() {
            Ok(script) => {
                let check = script.find("sha256sum -c").unwrap();
                let runs = script.find("sh \"$t/install.sh\"").unwrap();
                assert!(check < runs);
                assert!(script.contains("HERMITBOX_NO_UP=1"));
            }
            Err(HostError::Unavailable(_)) => {}
            Err(other) => panic!("{other}"),
        }
    }

    #[test]
    fn credentials_never_print_their_key() {
        let c = Connection {
            url: "http://127.0.0.1:7331".into(),
            key: "secret-value".into(),
        };
        assert!(!format!("{c:?}").contains("secret-value"));
    }
}
