//! What every child process the app starts gets: no console window on Windows, none of the
//! AppImage's own library paths on Linux, and the user's login PATH where a desktop launched the
//! app with a short one. Not for choosing what to run.
use std::sync::OnceLock;
use tokio::process::Command;

/// Variables an AppImage sets for its own libraries; a child must not inherit them.
pub(crate) const APPIMAGE_ONLY: &[&str] = &[
    "LD_LIBRARY_PATH",
    "LD_PRELOAD",
    "PYTHONHOME",
    "PYTHONPATH",
    "PERLLIB",
    "GSETTINGS_SCHEMA_DIR",
    "GTK_PATH",
    "GTK_EXE_PREFIX",
    "GTK_DATA_PREFIX",
    "GTK_IM_MODULE_FILE",
    "GDK_PIXBUF_MODULE_FILE",
    "GDK_PIXBUF_MODULEDIR",
    "GIO_MODULE_DIR",
    "GIO_EXTRA_MODULES",
    "QT_PLUGIN_PATH",
    "APPDIR",
    "APPIMAGE",
    "OWD",
    "ARGV0",
];

/// PowerShell's `-EncodedCommand`: the script as UTF-16LE, in base64.
pub fn encode_powershell(script: &str) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(
        script
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<u8>>(),
    )
}

pub fn quiet(command: &mut Command) {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    if std::env::var_os("APPIMAGE").is_some() {
        for name in APPIMAGE_ONLY {
            command.env_remove(name);
        }
    }
    if let Some(path) = login_path() {
        command.env("PATH", path);
    }
}

/// The PATH a login shell has, merged before this process's own, on Linux and macOS. A desktop
/// starts apps with a short PATH (macOS's is /usr/bin:/bin:/usr/sbin:/sbin), so agents installed
/// with npm, Homebrew or their own installers would look absent.
pub fn login_path() -> Option<&'static str> {
    static PATH: OnceLock<Option<String>> = OnceLock::new();
    PATH.get_or_init(|| {
        if cfg!(windows) {
            return None;
        }
        let own = std::env::var("PATH").unwrap_or_default();
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
        let login = std::process::Command::new(shell)
            .args(["-lc", "printf %s \"$PATH\""])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        let home = std::env::var("HOME").unwrap_or_default();
        let extra = [
            format!("{home}/.local/bin"),
            "/opt/homebrew/bin".into(),
            "/usr/local/bin".into(),
        ];
        let mut seen = Vec::<String>::new();
        for part in login
            .split(':')
            .chain(own.split(':'))
            .map(str::to_owned)
            .chain(extra)
        {
            if !part.is_empty() && !seen.contains(&part) {
                seen.push(part);
            }
        }
        Some(seen.join(":"))
    })
    .as_deref()
}
