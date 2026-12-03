//! Removes Hermitbox Desktop and everything it put on this machine, from the window or as
//! `hermitbox-desktop --uninstall`: the agents' hermitbox entries, hermitbox inside its Linux
//! layer with its sandboxes (`Layer::remove`), the app's data, logs and caches, and the app itself.
//! Files the running app still holds (its webview's data, its own binary) go once it has quit, by a
//! small detached script that waits for it. What stays (Windows features other programs share, a
//! package only root removes) is named with how to remove it. Not for stopping hermitbox while
//! keeping it: quitting the app does that.
use crate::agents::{self, State};
use crate::host::{Layer, Progress, Report, env};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tokio::process::Command;

/// What an uninstall did, in words for the person.
#[derive(Serialize, Default, Debug)]
pub struct Outcome {
    pub removed: Vec<String>,
    /// Removed once the app has quit.
    pub after: Vec<String>,
    /// What stays, each with how to remove it.
    pub left: Vec<String>,
    pub failed: Vec<String>,
}

impl Outcome {
    /// The outcome as plain lines, for the command line.
    pub fn text(&self) -> String {
        let mut lines = Vec::new();
        for (head, items) in [
            ("Removed", &self.removed),
            ("Removed once this command ends", &self.after),
            ("Left in place", &self.left),
            ("Failed", &self.failed),
        ] {
            if !items.is_empty() {
                lines.push(format!("{head}:"));
                lines.extend(items.iter().map(|i| format!("  - {i}")));
            }
        }
        lines.join("\n")
    }
}

/// `hermitbox-desktop --uninstall`: the same removal as the window's, with progress on standard
/// error and the outcome on standard output; it fails if any part did.
pub fn command(data: PathBuf) -> i32 {
    let Ok(runtime) = tokio::runtime::Runtime::new() else {
        return 1;
    };
    let layer = Layer::for_this_machine(data.clone());
    let report = |p: Progress| eprintln!("{}", p.detail);
    let outcome = runtime.block_on(run(&layer, &data, &report));
    println!("{}", outcome.text());
    i32::from(!outcome.failed.is_empty())
}

/// The command that does the same as the window's Remove, for this copy of the app, as its own
/// shell would take it (PowerShell on Windows).
pub fn command_line() -> String {
    let exe = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
        .unwrap_or_default();
    removal_line(&exe.display().to_string(), cfg!(windows))
}

/// `exe --uninstall`, quoted for PowerShell (a quote doubled) or `sh`.
fn removal_line(exe: &str, windows: bool) -> String {
    if windows {
        format!("& '{}' --uninstall", exe.replace('\'', "''"))
    } else {
        format!("{} --uninstall", crate::host::release::quote(exe))
    }
}

/// How this copy of the app was installed, which decides how it goes.
#[derive(Debug, PartialEq)]
pub enum Installed {
    /// A file or bundle the user owns: removed once the app has quit.
    Path(PathBuf),
    /// Windows' per-user installer: its own uninstaller runs once the app has quit.
    Uninstaller(PathBuf),
    /// A system package (deb or rpm): only root removes it.
    Package,
    /// A build run from where it was built.
    Unpackaged,
}

/// Where this app is installed, from its own executable's path (and the AppImage's, on Linux).
pub fn installed(exe: &Path, appimage: Option<&Path>) -> Installed {
    if let Some(image) = appimage {
        return Installed::Path(image.to_path_buf());
    }
    if let Some(bundle) = exe
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
    {
        return Installed::Path(bundle.to_path_buf());
    }
    if let Some(dir) = exe.parent() {
        let uninstaller = dir.join("uninstall.exe");
        if uninstaller.exists() {
            return Installed::Uninstaller(uninstaller);
        }
        if dir.starts_with("/usr") || dir.starts_with("/opt") {
            return Installed::Package;
        }
    }
    Installed::Unpackaged
}

/// The app's own data and the folders its webview and the system keep for it, by its identifier.
pub fn app_folders(data: &Path) -> Vec<PathBuf> {
    let id = data
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut folders = vec![data.to_path_buf()];
    for base in [dirs::cache_dir(), dirs::data_dir(), dirs::config_dir()]
        .into_iter()
        .flatten()
    {
        folders.push(base.join(&id));
    }
    if cfg!(target_os = "macos")
        && let Some(home) = dirs::home_dir()
    {
        let library = home.join("Library");
        folders.push(library.join("WebKit").join(&id));
        folders.push(library.join("HTTPStorages").join(&id));
        folders.push(
            library
                .join("Saved Application State")
                .join(format!("{id}.savedState")),
        );
        folders.push(library.join("Preferences").join(format!("{id}.plist")));
    }
    folders.sort();
    folders.dedup();
    folders.into_iter().filter(|p| p.exists()).collect()
}

/// Removes the hermitbox entry from every agent connected to it.
pub async fn disconnect_agents(report: Report<'_>, out: &mut Outcome) {
    report(Progress::new(
        "agents",
        "Disconnecting your agents from hermitbox",
    ));
    for agent in agents::ALL {
        if agents::state(agent) == State::Connected {
            match agents::disconnect(agent).await {
                Ok(State::Connected) => out
                    .failed
                    .push(format!("{} still lists hermitbox", agent.name())),
                Ok(_) => out
                    .removed
                    .push(format!("{}'s hermitbox connection", agent.name())),
                Err(e) => out.failed.push(format!("{}: {e}", agent.name())),
            }
        }
    }
}

/// Removes hermitbox, its sandboxes and the layer the app made for it.
pub async fn remove_layer(layer: &Layer, report: Report<'_>, out: &mut Outcome) {
    match layer.remove(report).await {
        Ok(done) => {
            out.removed.extend(done.removed);
            out.left.extend(done.left);
        }
        Err(e) => out.failed.push(e.to_string()),
    }
}

/// Disconnects the agents, removes hermitbox and its layer, and hands the app's files to a script
/// that removes them once this process has quit. The caller quits next.
pub async fn run(layer: &Layer, data: &Path, report: Report<'_>) -> Outcome {
    let mut out = Outcome::default();
    disconnect_agents(report, &mut out).await;
    remove_layer(layer, report, &mut out).await;
    report(Progress::new(
        "files",
        "Removing the app's data, logs and caches",
    ));
    let mut paths = app_folders(data);
    let exe = std::env::current_exe().unwrap_or_default();
    let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from);
    let mut uninstaller = None;
    match installed(&exe, appimage.as_deref()) {
        Installed::Path(p) => paths.push(p),
        Installed::Uninstaller(u) => uninstaller = Some(u),
        Installed::Package => out.left.push("The Hermitbox package stays: remove it as root with your package manager (sudo apt remove hermitbox, or sudo dnf remove hermitbox).".into()),
        Installed::Unpackaged => out.left.push(format!("This build isn't installed; delete {} yourself.", exe.display())),
    }
    out.after = paths.iter().map(|p| p.display().to_string()).collect();
    if uninstaller.is_some() {
        out.after
            .push("Hermitbox Desktop, with Windows' own uninstaller".into());
    }
    if let Err(e) = after_quit(std::process::id(), &paths, uninstaller.as_deref()) {
        out.failed
            .push(format!("removing the app's files after it quits: {e}"));
    }
    out
}

/// Starts the script that waits for `pid` to end, then removes `paths` and runs `uninstaller`.
fn after_quit(pid: u32, paths: &[PathBuf], uninstaller: Option<&Path>) -> std::io::Result<()> {
    let mut command = if cfg!(windows) {
        let quote = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', "''"));
        let list: Vec<_> = paths.iter().map(|p| quote(p)).collect();
        let mut script = format!(
            "Wait-Process -Id {pid} -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 500; foreach ($p in @({})) {{ Remove-Item -LiteralPath $p -Recurse -Force -ErrorAction SilentlyContinue }}",
            list.join(",")
        );
        if let Some(u) = uninstaller {
            script.push_str(&format!(
                "; Start-Process -FilePath {} -ArgumentList '/S' -Wait",
                quote(u)
            ));
        }
        let mut command = Command::new("powershell.exe");
        command.args([
            "-NoProfile",
            "-NonInteractive",
            "-EncodedCommand",
            &env::encode_powershell(&script),
        ]);
        command
    } else {
        let mut command = Command::new("sh");
        command
            .args([
                "-c",
                "pid=$1; shift; while kill -0 \"$pid\" 2>/dev/null; do sleep 0.2; done; rm -rf -- \"$@\"",
                "sh",
                &pid.to_string(),
            ])
            .args(paths);
        #[cfg(unix)]
        command.process_group(0);
        command
    };
    env::quiet(&mut command);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_removal_command_quotes_an_apostrophe() {
        assert_eq!(
            removal_line("/home/o'connor/Hermitbox.AppImage", false),
            r"'/home/o'\''connor/Hermitbox.AppImage' --uninstall"
        );
        assert_eq!(
            removal_line(r"C:\Users\O'Connor\Hermitbox.exe", true),
            r"& 'C:\Users\O''Connor\Hermitbox.exe' --uninstall"
        );
    }

    #[test]
    fn an_appimage_goes_as_its_file() {
        assert_eq!(
            installed(
                Path::new("/tmp/.mount_x/usr/bin/hermitbox-desktop"),
                Some(Path::new("/home/u/Hermitbox.AppImage"))
            ),
            Installed::Path("/home/u/Hermitbox.AppImage".into())
        );
    }

    #[test]
    fn a_mac_app_goes_as_its_bundle() {
        assert_eq!(
            installed(
                Path::new("/Applications/Hermitbox.app/Contents/MacOS/hermitbox-desktop"),
                None
            ),
            Installed::Path("/Applications/Hermitbox.app".into())
        );
    }

    #[test]
    fn a_system_package_is_left_to_root() {
        assert_eq!(
            installed(Path::new("/usr/bin/hermitbox-desktop"), None),
            Installed::Package
        );
    }

    #[test]
    fn windows_runs_the_installers_own_uninstaller() {
        let dir = std::env::temp_dir().join(format!("hbx-uninstall-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("uninstall.exe"), b"").unwrap();
        assert_eq!(
            installed(&dir.join("hermitbox-desktop.exe"), None),
            Installed::Uninstaller(dir.join("uninstall.exe"))
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_waiting_script_removes_what_it_was_given_once_the_process_ends() {
        let dir = std::env::temp_dir().join(format!("hbx-after-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("inside")).unwrap();
        let mut sleeper = std::process::Command::new("sleep")
            .arg("1")
            .spawn()
            .unwrap();
        after_quit(sleeper.id(), std::slice::from_ref(&dir), None).unwrap();
        assert!(dir.exists(), "removed while the process still ran");
        sleeper.wait().unwrap();
        for _ in 0..50 {
            if !dir.exists() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("{} is still there after the process ended", dir.display());
    }
}
