//! Platform-specific installation and restart for verified desktop updates: atomic AppImage
//! replacement on Linux, `.dmg` mount and `Hermitbox.app` bundle swap on macOS, and silent NSIS
//! `/S` handoff after exit on Windows. Only runs after SHA-512 and ML-DSA-65 verification have
//! succeeded; not for fetching or checking signatures.
use crate::updater::UpdateError;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(unix)]
static NONCE: AtomicU64 = AtomicU64::new(1);

#[cfg(unix)]
fn next_nonce() -> u64 {
    NONCE.fetch_add(1, Ordering::Relaxed)
}

/// The installed application location that will be replaced on this platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallTarget {
    AppImage(PathBuf),
    MacApp(PathBuf),
    WindowsExe(PathBuf),
}

/// Finds the currently installed application location that this platform's updater can replace,
/// or refuses with a clear reason (for example, a `.deb`/`.rpm` Linux install without `APPIMAGE`,
/// or a macOS binary outside a `.app` bundle).
pub fn detect_target() -> Result<InstallTarget, UpdateError> {
    #[cfg(target_os = "linux")]
    {
        detect_linux_appimage(std::env::var_os("APPIMAGE").map(PathBuf::from))
    }
    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe().map_err(|source| UpdateError::Io {
            what: "finding the running application".into(),
            source,
        })?;
        detect_macos_bundle(&exe)
    }
    #[cfg(target_os = "windows")]
    {
        let exe = std::env::current_exe().map_err(|source| UpdateError::Io {
            what: "finding the running application".into(),
            source,
        })?;
        detect_windows_exe(&exe)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        Err(UpdateError::UnsupportedInstall(format!(
            "in-app updates are not supported on {}",
            std::env::consts::OS
        )))
    }
}

/// Validates a Linux `APPIMAGE` path without following symlinks.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn detect_linux_appimage(
    appimage: Option<PathBuf>,
) -> Result<InstallTarget, UpdateError> {
    let Some(path) = appimage.filter(|p| !p.as_os_str().is_empty()) else {
        return Err(UpdateError::UnsupportedInstall(
            "this Linux installation is not an AppImage (APPIMAGE is unset); update it through your package manager or download from https://dl.hbx.sh".into(),
        ));
    };
    let meta = std::fs::symlink_metadata(&path).map_err(|source| UpdateError::Io {
        what: format!("reading {}", path.display()),
        source,
    })?;
    if meta.file_type().is_symlink() {
        return Err(UpdateError::UnsupportedInstall(format!(
            "refusing to replace symlink {}",
            path.display()
        )));
    }
    if !meta.file_type().is_file() {
        return Err(UpdateError::UnsupportedInstall(format!(
            "{} is not a regular file",
            path.display()
        )));
    }
    Ok(InstallTarget::AppImage(path))
}

/// Resolves `<bundle>.app` from `<bundle>.app/Contents/MacOS/<bin>`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn mac_bundle_from_exe(exe: &Path) -> Option<PathBuf> {
    let macos_dir = exe.parent()?;
    if macos_dir.file_name()?.to_str()? != "MacOS" {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if contents_dir.file_name()?.to_str()? != "Contents" {
        return None;
    }
    let bundle = contents_dir.parent()?;
    if bundle.extension()?.to_str()? != "app" {
        return None;
    }
    Some(bundle.to_path_buf())
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn detect_macos_bundle(exe: &Path) -> Result<InstallTarget, UpdateError> {
    let Some(bundle) = mac_bundle_from_exe(exe) else {
        return Err(UpdateError::UnsupportedInstall(format!(
            "{} is not running from a macOS .app bundle",
            exe.display()
        )));
    };
    let meta = std::fs::symlink_metadata(&bundle).map_err(|source| UpdateError::Io {
        what: format!("reading {}", bundle.display()),
        source,
    })?;
    if meta.file_type().is_symlink() {
        return Err(UpdateError::UnsupportedInstall(format!(
            "refusing to replace symlink {}",
            bundle.display()
        )));
    }
    if !meta.file_type().is_dir() {
        return Err(UpdateError::UnsupportedInstall(format!(
            "{} is not an application bundle directory",
            bundle.display()
        )));
    }
    Ok(InstallTarget::MacApp(bundle))
}

/// Strips a Windows `\\?\` verbatim prefix if present so PowerShell / NSIS receive a normal path.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn strip_windows_verbatim(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn detect_windows_exe(exe: &Path) -> Result<InstallTarget, UpdateError> {
    let clean = strip_windows_verbatim(exe);
    let meta = std::fs::symlink_metadata(&clean).map_err(|source| UpdateError::Io {
        what: format!("reading {}", clean.display()),
        source,
    })?;
    if meta.file_type().is_symlink() {
        return Err(UpdateError::UnsupportedInstall(format!(
            "refusing to replace symlink {}",
            clean.display()
        )));
    }
    if !meta.file_type().is_file() {
        return Err(UpdateError::UnsupportedInstall(format!(
            "{} is not a regular executable",
            clean.display()
        )));
    }
    Ok(InstallTarget::WindowsExe(clean))
}

/// The SHA-512 of the file at `path`, as lowercase hex.
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn digest_of(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha512};
    let mut hasher = Sha512::new();
    std::io::copy(&mut std::fs::File::open(path)?, &mut hasher)?;
    Ok(hex::encode(hasher.finalize()))
}

/// Refuses the staged file unless it still has the digest that was verified against the signed
/// statement, right before it is handed to the platform's tool.
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn recheck(staged: &Path, sha512: &str) -> Result<(), UpdateError> {
    let got = digest_of(staged).map_err(|source| UpdateError::Io {
        what: format!("reading {}", staged.display()),
        source,
    })?;
    if got != sha512 {
        return Err(UpdateError::Install(format!(
            "{} changed after it was verified (SHA-512 {got}, verified {sha512})",
            staged.display()
        )));
    }
    Ok(())
}

/// Installs the already-verified package at `staged`, whose verified SHA-512 is `sha512`, into
/// `target` and schedules the updated app to restart once this process exits. The bytes installed
/// are checked against `sha512` again, so a file changed after verification is never installed.
pub fn install_and_restart(
    staged: &Path,
    sha512: &str,
    target: &InstallTarget,
    data_dir: &Path,
    relaunch_args: &[String],
) -> Result<(), UpdateError> {
    match target {
        #[cfg(target_os = "linux")]
        InstallTarget::AppImage(path) => {
            let _ = data_dir;
            replace_appimage(staged, sha512, path)?;
            spawn_appimage_restart(std::process::id(), path, relaunch_args)
        }
        #[cfg(target_os = "macos")]
        InstallTarget::MacApp(bundle) => {
            recheck(staged, sha512)?;
            let old_bundle = replace_macos_bundle(staged, bundle, data_dir)?;
            spawn_macos_restart(std::process::id(), &old_bundle, bundle, relaunch_args)
        }
        #[cfg(target_os = "windows")]
        InstallTarget::WindowsExe(exe) => {
            recheck(staged, sha512)?;
            spawn_windows_install_and_restart(
                std::process::id(),
                staged,
                sha512,
                exe,
                data_dir,
                relaunch_args,
            )
        }
        #[allow(unreachable_patterns)]
        _ => {
            let _ = (staged, sha512, data_dir, relaunch_args);
            Err(UpdateError::UnsupportedInstall(format!(
                "install target {target:?} does not match {}",
                std::env::consts::OS
            )))
        }
    }
}

/// Copies the staged AppImage beside `target`, hashing exactly the bytes it writes, and renames it
/// over `target` only when they are the verified `sha512`.
#[cfg(target_os = "linux")]
fn replace_appimage(staged: &Path, sha512: &str, target: &Path) -> Result<(), UpdateError> {
    use std::fs::{OpenOptions, Permissions};
    use std::os::unix::fs::PermissionsExt;

    let meta = std::fs::symlink_metadata(target).map_err(|source| UpdateError::Io {
        what: format!("checking {}", target.display()),
        source,
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(UpdateError::UnsupportedInstall(format!(
            "refusing to replace non-regular path {}",
            target.display()
        )));
    }
    let parent = target.parent().ok_or_else(|| {
        UpdateError::Install(format!("{} has no parent directory", target.display()))
    })?;
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Hermitbox.AppImage");
    let sibling = parent.join(format!(
        ".{name}.update.{}.{}",
        std::process::id(),
        next_nonce()
    ));

    let write_res = (|| -> std::io::Result<String> {
        use sha2::{Digest, Sha512};
        use std::io::{Read, Write};
        let mut src = std::fs::File::open(staged)?;
        let mut dst = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&sibling)?;
        let mut hasher = Sha512::new();
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            dst.write_all(&buf[..n])?;
        }
        dst.sync_all()?;
        std::fs::set_permissions(&sibling, Permissions::from_mode(0o755))?;
        Ok(hex::encode(hasher.finalize()))
    })();
    let written = match write_res {
        Ok(digest) => digest,
        Err(source) => {
            let _ = std::fs::remove_file(&sibling);
            return Err(UpdateError::Io {
                what: format!("staging update beside {}", target.display()),
                source,
            });
        }
    };
    if written != sha512 {
        let _ = std::fs::remove_file(&sibling);
        return Err(UpdateError::Install(format!(
            "{} changed after it was verified (SHA-512 {written}, verified {sha512})",
            staged.display()
        )));
    }

    if let Err(source) = std::fs::rename(&sibling, target) {
        let _ = std::fs::remove_file(&sibling);
        return Err(UpdateError::Io {
            what: format!("replacing {}", target.display()),
            source,
        });
    }
    let _ = std::fs::remove_file(staged);
    Ok(())
}

#[cfg(target_os = "linux")]
fn spawn_appimage_restart(
    wait_pid: u32,
    target: &Path,
    relaunch_args: &[String],
) -> Result<(), UpdateError> {
    use std::process::{Command, Stdio};

    // Wait for `wait_pid` to exit (so RunEvent::Exit finishes) and launch the new AppImage without
    // the old AppImage's library paths. APPIMAGE_EXTRACT_AND_RUN is intentionally kept.
    let script = concat!(
        "old=$1; app=$2; shift 2; ",
        "i=0; while [ \"$i\" -lt 100 ] && kill -0 \"$old\" 2>/dev/null; ",
        "do sleep 0.1; i=$((i + 1)); done; ",
        "exec \"$app\" \"$@\""
    );
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg(script)
        .arg("_")
        .arg(wait_pid.to_string())
        .arg(target)
        .args(relaunch_args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for var in crate::host::env::APPIMAGE_ONLY {
        cmd.env_remove(var);
    }
    cmd.spawn().map_err(|source| UpdateError::Io {
        what: "scheduling AppImage restart".into(),
        source,
    })?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn replace_macos_bundle(
    staged_dmg: &Path,
    bundle: &Path,
    data_dir: &Path,
) -> Result<PathBuf, UpdateError> {
    use std::process::{Command, Stdio};

    struct MountGuard {
        path: PathBuf,
        mounted: bool,
    }
    impl Drop for MountGuard {
        fn drop(&mut self) {
            if self.mounted {
                let ok = Command::new("/usr/bin/hdiutil")
                    .args(["detach", "-quiet"])
                    .arg(&self.path)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if !ok {
                    let _ = Command::new("/usr/bin/hdiutil")
                        .args(["detach", "-force", "-quiet"])
                        .arg(&self.path)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
            }
            let _ = std::fs::remove_dir(&self.path);
        }
    }

    let meta = std::fs::symlink_metadata(bundle).map_err(|source| UpdateError::Io {
        what: format!("checking {}", bundle.display()),
        source,
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Err(UpdateError::UnsupportedInstall(format!(
            "refusing to replace non-bundle path {}",
            bundle.display()
        )));
    }
    let parent = bundle.parent().ok_or_else(|| {
        UpdateError::Install(format!("{} has no parent directory", bundle.display()))
    })?;

    let pid = std::process::id();
    let nonce = next_nonce();
    let mountpoint = data_dir
        .join("updates")
        .join(format!("mount-{pid}-{nonce}"));
    crate::make_dirs(&mountpoint, 0o700).map_err(|source| UpdateError::Io {
        what: format!("creating mountpoint {}", mountpoint.display()),
        source,
    })?;
    let mut guard = MountGuard {
        path: mountpoint.clone(),
        mounted: false,
    };

    let attach = Command::new("/usr/bin/hdiutil")
        .args([
            "attach",
            "-nobrowse",
            "-readonly",
            "-noautoopen",
            "-mountpoint",
        ])
        .arg(&mountpoint)
        .arg(staged_dmg)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| UpdateError::Io {
            what: "running hdiutil attach".into(),
            source,
        })?;
    if !attach.status.success() {
        return Err(UpdateError::Install(format!(
            "hdiutil attach failed ({}): {}",
            attach.status,
            String::from_utf8_lossy(&attach.stderr).trim()
        )));
    }
    guard.mounted = true;

    let src_app = mountpoint.join("Hermitbox.app");
    let src_meta = std::fs::symlink_metadata(&src_app)
        .map_err(|_| UpdateError::Install("disk image does not contain Hermitbox.app".into()))?;
    if src_meta.file_type().is_symlink() || !src_meta.file_type().is_dir() {
        return Err(UpdateError::Install(
            "Hermitbox.app inside disk image is not a real application bundle".into(),
        ));
    }
    let src_bin = src_app.join("Contents/MacOS/hermitbox-desktop");
    let bin_meta = std::fs::symlink_metadata(&src_bin).map_err(|_| {
        UpdateError::Install(
            "Hermitbox.app inside disk image has no hermitbox-desktop binary".into(),
        )
    })?;
    if bin_meta.file_type().is_symlink() || !bin_meta.file_type().is_file() {
        return Err(UpdateError::Install(
            "hermitbox-desktop inside disk image is not a regular file".into(),
        ));
    }

    let new_bundle = parent.join(format!(".Hermitbox.app.new.{pid}.{nonce}"));
    let copy = Command::new("/usr/bin/ditto")
        .arg(&src_app)
        .arg(&new_bundle)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| UpdateError::Io {
            what: "copying Hermitbox.app with ditto".into(),
            source,
        })?;
    if !copy.status.success() {
        let _ = std::fs::remove_dir_all(&new_bundle);
        return Err(UpdateError::Install(format!(
            "ditto failed ({}): {}",
            copy.status,
            String::from_utf8_lossy(&copy.stderr).trim()
        )));
    }
    let _ = Command::new("/usr/bin/xattr")
        .args(["-dr", "com.apple.quarantine"])
        .arg(&new_bundle)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    drop(guard);
    let _ = std::fs::remove_file(staged_dmg);

    let old_bundle = parent.join(format!(".Hermitbox.app.old.{pid}.{nonce}"));
    if let Err(source) = std::fs::rename(bundle, &old_bundle) {
        let _ = std::fs::remove_dir_all(&new_bundle);
        return Err(UpdateError::Io {
            what: format!("moving existing bundle {}", bundle.display()),
            source,
        });
    }
    if let Err(source) = std::fs::rename(&new_bundle, bundle) {
        let _ = std::fs::rename(&old_bundle, bundle);
        let _ = std::fs::remove_dir_all(&new_bundle);
        return Err(UpdateError::Io {
            what: format!("installing new bundle {}", bundle.display()),
            source,
        });
    }
    Ok(old_bundle)
}

#[cfg(target_os = "macos")]
fn spawn_macos_restart(
    wait_pid: u32,
    old_bundle: &Path,
    bundle: &Path,
    relaunch_args: &[String],
) -> Result<(), UpdateError> {
    use std::process::{Command, Stdio};

    let mut cmd = Command::new("/bin/sh");
    if relaunch_args.is_empty() {
        let script = concat!(
            "old=$1; old_app=$2; app=$3; ",
            "i=0; while [ \"$i\" -lt 100 ] && kill -0 \"$old\" 2>/dev/null; ",
            "do sleep 0.1; i=$((i + 1)); done; ",
            "rm -rf \"$old_app\"; ",
            "/usr/bin/open -n \"$app\""
        );
        cmd.arg("-c")
            .arg(script)
            .arg("_")
            .arg(wait_pid.to_string())
            .arg(old_bundle)
            .arg(bundle);
    } else {
        let bin = bundle.join("Contents/MacOS/hermitbox-desktop");
        let script = concat!(
            "old=$1; old_app=$2; bin=$3; shift 3; ",
            "i=0; while [ \"$i\" -lt 100 ] && kill -0 \"$old\" 2>/dev/null; ",
            "do sleep 0.1; i=$((i + 1)); done; ",
            "rm -rf \"$old_app\"; ",
            "exec \"$bin\" \"$@\""
        );
        cmd.arg("-c")
            .arg(script)
            .arg("_")
            .arg(wait_pid.to_string())
            .arg(old_bundle)
            .arg(&bin)
            .args(relaunch_args);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|source| UpdateError::Io {
            what: "scheduling macOS restart".into(),
            source,
        })?;
    Ok(())
}

/// Encodes a PowerShell script as UTF-16LE Base64 for `-EncodedCommand`, avoiding Win32
/// command-line quote stripping.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn encode_powershell_command(script: &str) -> String {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    let utf16le: Vec<u8> = script
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    STANDARD.encode(utf16le)
}

#[cfg(target_os = "windows")]
fn spawn_windows_install_and_restart(
    wait_pid: u32,
    staged_installer: &Path,
    sha512: &str,
    exe: &Path,
    data_dir: &Path,
    relaunch_args: &[String],
) -> Result<(), UpdateError> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    // Win32 Process Creation Flags (Microsoft Learn: Process Creation Flags).
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let installer = strip_windows_verbatim(staged_installer);
    let inst_meta = std::fs::symlink_metadata(&installer).map_err(|source| UpdateError::Io {
        what: format!("checking {}", installer.display()),
        source,
    })?;
    if inst_meta.file_type().is_symlink() || !inst_meta.file_type().is_file() {
        return Err(UpdateError::Install(format!(
            "staged installer {} is not a regular file",
            installer.display()
        )));
    }

    let log_path = strip_windows_verbatim(&data_dir.join("updates").join("install.log"));
    let args_json = serde_json::to_string(relaunch_args)
        .map_err(|e| UpdateError::Install(format!("encoding restart arguments: {e}")))?;

    // Fixed script with all paths and arguments supplied via environment variables (no quoting or
    // interpolation of untrusted paths into script source), encoded via -EncodedCommand so Win32
    // command-line parsing never strips quotes.
    let script = r#"
$ErrorActionPreference = 'Stop'
try {
  Wait-Process -Id ([int]$env:HB_UPD_PID) -Timeout 30 -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 300
  # The installer runs only with the digest verified against the signed statement.
  $got = (Get-FileHash -Algorithm SHA512 -LiteralPath $env:HB_UPD_INSTALLER).Hash.ToLowerInvariant()
  if ($got -ne $env:HB_UPD_SHA512) {
    throw "the installer changed after it was verified (SHA-512 $got)"
  }
  $p = Start-Process -FilePath $env:HB_UPD_INSTALLER -ArgumentList '/S' -Wait -PassThru
  if ($p.ExitCode -ne 0) {
    throw "NSIS installer exited $($p.ExitCode)"
  }
  $argsList = @()
  if ($env:HB_UPD_ARGS_JSON) {
    $parsed = $env:HB_UPD_ARGS_JSON | ConvertFrom-Json
    if ($null -ne $parsed) {
      $argsList = @($parsed)
    }
  }
  if ($argsList.Count -gt 0) {
    $quoted = @()
    foreach ($a in $argsList) {
      $quoted += '"' + ($a -replace '"', '\"') + '"'
    }
    Start-Process -FilePath $env:HB_UPD_EXE -ArgumentList ($quoted -join ' ')
  } else {
    Start-Process -FilePath $env:HB_UPD_EXE
  }
} catch {
  $_ | Out-String | Out-File -LiteralPath $env:HB_UPD_LOG -Encoding utf8
  exit 1
} finally {
  Remove-Item -LiteralPath $env:HB_UPD_INSTALLER -Force -ErrorAction SilentlyContinue
}
"#;
    let encoded = encode_powershell_command(script);

    let ps = std::env::var_os("SystemRoot")
        .map(|root| {
            PathBuf::from(root)
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe")
        })
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("powershell.exe"));

    Command::new(ps)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
            &encoded,
        ])
        .env("HB_UPD_PID", wait_pid.to_string())
        .env("HB_UPD_INSTALLER", &installer)
        .env("HB_UPD_SHA512", sha512)
        .env("HB_UPD_EXE", exe)
        .env("HB_UPD_LOG", &log_path)
        .env("HB_UPD_ARGS_JSON", &args_json)
        .creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|source| UpdateError::Io {
            what: "scheduling Windows installer handoff".into(),
            source,
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_bundle_path_is_derived_from_contents_macos_exe() {
        let exe = Path::new("/Applications/Hermitbox.app/Contents/MacOS/hermitbox-desktop");
        assert_eq!(
            mac_bundle_from_exe(exe),
            Some(PathBuf::from("/Applications/Hermitbox.app"))
        );
        assert_eq!(
            mac_bundle_from_exe(Path::new("/usr/local/bin/hermitbox-desktop")),
            None
        );
    }

    #[test]
    fn strip_windows_verbatim_handles_extended_prefix() {
        assert_eq!(
            strip_windows_verbatim(Path::new(r"\\?\C:\Users\a\Hermitbox\hermitbox-desktop.exe")),
            PathBuf::from(r"C:\Users\a\Hermitbox\hermitbox-desktop.exe")
        );
        assert_eq!(
            strip_windows_verbatim(Path::new(r"C:\Users\a\Hermitbox\hermitbox-desktop.exe")),
            PathBuf::from(r"C:\Users\a\Hermitbox\hermitbox-desktop.exe")
        );
    }

    #[test]
    fn powershell_encoded_command_uses_utf16le_base64() {
        // "hi" in UTF-16LE is [0x68, 0x00, 0x69, 0x00], Base64 "aABpAA==".
        assert_eq!(encode_powershell_command("hi"), "aABpAA==");
    }

    #[test]
    fn linux_appimage_detection_refuses_missing_and_symlinks() {
        assert!(matches!(
            detect_linux_appimage(None),
            Err(UpdateError::UnsupportedInstall(_))
        ));
        #[cfg(unix)]
        {
            let dir = tempfile::tempdir().unwrap();
            let real = dir.path().join("real.AppImage");
            std::fs::write(&real, b"app").unwrap();
            let link = dir.path().join("link.AppImage");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            assert!(matches!(
                detect_linux_appimage(Some(link)),
                Err(UpdateError::UnsupportedInstall(_))
            ));
            assert_eq!(
                detect_linux_appimage(Some(real.clone())).unwrap(),
                InstallTarget::AppImage(real)
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_appimage_replaces_atomically_and_relaunches() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        use std::time::{Duration, Instant};

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Hermitbox.AppImage");
        let staged = dir.path().join("staged.AppImage");
        let marker = dir.path().join("restarted.txt");

        std::fs::write(&target, b"#!/bin/sh\necho old\n").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();

        std::fs::write(
            &staged,
            b"#!/bin/sh\nprintf '%s|%s' \"$1\" \"${LD_LIBRARY_PATH:-clean}\" > \"$2\"\n",
        )
        .unwrap();

        let sha = digest_of(&staged).unwrap();
        replace_appimage(&staged, &sha, &target).unwrap();
        assert!(!staged.exists(), "staged file should be cleaned up");
        let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o755);

        // Wait on a short-lived exited child PID so the restart helper executes immediately.
        let mut exited = Command::new("/bin/true").spawn().unwrap();
        let dead_pid = exited.id();
        let _ = exited.wait();

        spawn_appimage_restart(
            dead_pid,
            &target,
            &["ok".into(), marker.to_string_lossy().into_owned()],
        )
        .unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        while !marker.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "ok|clean");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_appimage_changed_after_verification_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Hermitbox.AppImage");
        let staged = dir.path().join("staged.AppImage");
        std::fs::write(&target, b"old").unwrap();
        std::fs::write(&staged, b"verified").unwrap();
        let verified = digest_of(&staged).unwrap();
        std::fs::write(&staged, b"swapped").unwrap();
        let err = replace_appimage(&staged, &verified, &target).unwrap_err();
        assert!(matches!(err, UpdateError::Install(_)), "{err}");
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(left.len(), 2, "no copy is left beside the AppImage");
    }

    #[test]
    fn recheck_refuses_a_file_changed_after_verification() {
        let dir = tempfile::tempdir().unwrap();
        let staged = dir.path().join("Hermitbox.pkg");
        std::fs::write(&staged, b"verified").unwrap();
        let verified = digest_of(&staged).unwrap();
        assert!(recheck(&staged, &verified).is_ok());
        std::fs::write(&staged, b"swapped").unwrap();
        assert!(matches!(
            recheck(&staged, &verified),
            Err(UpdateError::Install(_))
        ));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_dmg_install_swaps_bundle_atomically_and_relaunches() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        use std::time::{Duration, Instant};

        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let install_dir = dir.path().join("apps");
        std::fs::create_dir_all(&install_dir).unwrap();

        let old_app = install_dir.join("Hermitbox.app");
        let old_bin = old_app.join("Contents/MacOS/hermitbox-desktop");
        std::fs::create_dir_all(old_bin.parent().unwrap()).unwrap();
        std::fs::write(&old_bin, b"#!/bin/sh\necho old\n").unwrap();
        std::fs::set_permissions(&old_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let old_marker = old_app.join("Contents/Resources/old-marker");
        std::fs::create_dir_all(old_marker.parent().unwrap()).unwrap();
        std::fs::write(&old_marker, b"old").unwrap();

        let dmg_src = dir.path().join("dmg-src");
        let new_bin = dmg_src.join("Hermitbox.app/Contents/MacOS/hermitbox-desktop");
        std::fs::create_dir_all(new_bin.parent().unwrap()).unwrap();
        std::fs::write(&new_bin, b"#!/bin/sh\nprintf '%s' \"$1\" > \"$2\"\n").unwrap();
        std::fs::set_permissions(&new_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let dmg = dir.path().join("Hermitbox-99.0.0.dmg");
        let created = Command::new("/usr/bin/hdiutil")
            .args(["create", "-volname", "Hermitbox", "-srcfolder"])
            .arg(&dmg_src)
            .args(["-ov", "-format", "UDZO"])
            .arg(&dmg)
            .status()
            .unwrap();
        assert!(created.success(), "hdiutil create failed");

        let backup = replace_macos_bundle(&dmg, &old_app, &data).unwrap();
        assert!(!old_marker.exists(), "old bundle marker must be gone");
        assert!(backup.exists(), "old bundle should be moved aside");

        let mut exited = Command::new("/usr/bin/true").spawn().unwrap();
        let dead_pid = exited.id();
        let _ = exited.wait();
        let restarted = dir.path().join("restarted.txt");
        spawn_macos_restart(
            dead_pid,
            &backup,
            &old_app,
            &["macos-ok".into(), restarted.to_string_lossy().into_owned()],
        )
        .unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        while (!restarted.exists() || backup.exists()) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(std::fs::read_to_string(&restarted).unwrap(), "macos-ok");
        assert!(!backup.exists(), "old bundle backup must be cleaned up");
    }
}
