//! The hermitbox release files `hermitbox up --from-dir` and `hermitbox upgrade --from-dir` read
//! (`SHA256SUMS`, the host bundle and its signature), downloaded by the app itself with its own
//! downloader, which shows progress and resumes through dropped and stalled connections, then
//! handed to the layer's Linux. `SHA256SUMS` is pinned by digest and names the other two; the CLI
//! checks the bundle's digest and signature again, as it does for its own downloads. Not for
//! installing the CLI (`install_script`) or running hermitbox (`ensure`).
use super::{HostError, Layer, Progress, Report, io};
use crate::pins::{self, PINS, Pinned};
use std::path::{Path, PathBuf};

/// The host bundle for this machine's processor, named as hermitbox's release names it
/// (`hermitbox-bundle-linux-${process.arch}.tar.gz`, Node's names for the processors).
pub fn bundle_name() -> Option<&'static str> {
    match std::env::consts::ARCH {
        "x86_64" => Some("hermitbox-bundle-linux-x64.tar.gz"),
        "aarch64" => Some("hermitbox-bundle-linux-arm64.tar.gz"),
        _ => None,
    }
}

/// The SHA-256 that a `SHA256SUMS` file gives for `name` (`<digest>  <name>` or `<digest> *<name>`).
pub fn listed(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (digest, file) = line.split_once(' ')?;
        let file = file.strip_prefix([' ', '*']).unwrap_or(file);
        (file == name && digest.len() == 64).then(|| digest.to_ascii_lowercase())
    })
}

/// Where the app keeps the release while hermitbox installs from it.
pub fn dir(data: &Path) -> PathBuf {
    data.join(format!("hermitbox-{}", PINS.hermitbox.version))
}

/// Downloads the pinned release's files for this machine into `dir`.
pub async fn fetch(dir: &Path, report: Report<'_>) -> Result<(), HostError> {
    let version = &PINS.hermitbox.version;
    let bundle = bundle_name().ok_or_else(|| {
        HostError::Unavailable(format!(
            "hermitbox has no host bundle for {}",
            std::env::consts::ARCH
        ))
    })?;
    let sums = Pinned {
        url: PINS.hermitbox.sums.clone(),
        sha256: PINS.hermitbox.sums_sha256.clone(),
    };
    pins::fetch(&sums, &dir.join("SHA256SUMS"), |_, _| {}).await?;
    let text = std::fs::read_to_string(dir.join("SHA256SUMS"))
        .map_err(io("reading the release's SHA256SUMS"))?;
    let base = sums.url.trim_end_matches("SHA256SUMS");
    for name in [format!("{bundle}.sig"), bundle.to_string()] {
        let sha256 = listed(&text, &name).ok_or_else(|| {
            HostError::Unavailable(format!(
                "hermitbox {version}'s SHA256SUMS doesn't list {name}"
            ))
        })?;
        let pin = Pinned {
            url: format!("{base}{name}"),
            sha256,
        };
        pins::fetch(&pin, &dir.join(&name), |done, total| {
            report(Progress {
                done: Some(done),
                total,
                ..Progress::new("download", format!("Downloading hermitbox {version}"))
            })
        })
        .await?;
    }
    std::fs::write(dir.join("VERSION"), format!("{version}\n"))
        .map_err(io("writing the release's VERSION"))?;
    Ok(())
}

/// A shell word for `dir` as the layer's Linux reaches it. The Lima VM shares nothing with macOS,
/// so the files are streamed into it; WSL reads Windows' drives under `/mnt`.
pub async fn stage(layer: &Layer, dir: &Path, report: Report<'_>) -> Result<String, HostError> {
    match layer {
        Layer::Native(_) => Ok(quote(&dir.display().to_string())),
        Layer::Wsl(_) => wsl_path(dir)
            .map(|p| quote(&p))
            .ok_or_else(|| HostError::Unavailable(format!("WSL can't reach {}", dir.display()))),
        Layer::Lima(_) => {
            report(Progress::new(
                "download",
                "Copying hermitbox into the Linux VM",
            ));
            for name in std::fs::read_dir(dir)
                .map_err(io("reading the release folder"))?
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.ends_with(".partial"))
            {
                let file =
                    std::fs::File::open(dir.join(&name)).map_err(io("opening a release file"))?;
                let mut command = layer.shell(&format!(
                    "mkdir -p {IN_VM} && cat > {IN_VM}/{}",
                    quote(&name)
                ));
                command.stdin(std::process::Stdio::from(file));
                let output = command.output().await.map_err(io("copying into the VM"))?;
                if !output.status.success() {
                    return Err(HostError::Command {
                        what: format!("copying {name} into the Linux VM"),
                        status: output.status.to_string(),
                        output: String::from_utf8_lossy(&output.stderr).into_owned(),
                    });
                }
            }
            Ok(IN_VM.into())
        }
    }
}

/// Where the release goes inside the Lima VM, as a shell word.
const IN_VM: &str = "\"$HOME/.cache/hermitbox-desktop/release\"";

/// Removes the release once hermitbox has its own copy.
pub async fn clean(layer: &Layer, dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
    if let Layer::Lima(_) = layer {
        let _ = super::run(
            layer,
            "removing the copied release",
            &format!("rm -rf {IN_VM}"),
        )
        .await;
    }
}

/// A Windows path as WSL mounts it: `C:\Users\a` is `/mnt/c/Users/a`.
pub fn wsl_path(path: &Path) -> Option<String> {
    let text = path.display().to_string();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let mut chars = text.chars();
    let drive = chars.next().filter(char::is_ascii_alphabetic)?;
    if chars.next() != Some(':') {
        return None;
    }
    let rest = chars.as_str().replace('\\', "/");
    Some(format!("/mnt/{}{rest}", drive.to_ascii_lowercase()))
}

/// `s` in single quotes for `sh`.
pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_name_the_bundle_and_its_signature() {
        let sums = "ccc9303bff6be768857dcde9c67ad861b605cca5690821dded11965770660ff6  hermitbox-bundle-linux-x64.tar.gz\n\
                    e8552b77309853b11ecbfd5bb41c6008a1d73ba85cc1d793a9e43f7a102b4290 *hermitbox-bundle-linux-x64.tar.gz.sig\n";
        assert_eq!(
            listed(sums, "hermitbox-bundle-linux-x64.tar.gz").as_deref(),
            Some("ccc9303bff6be768857dcde9c67ad861b605cca5690821dded11965770660ff6")
        );
        assert_eq!(
            listed(sums, "hermitbox-bundle-linux-x64.tar.gz.sig").as_deref(),
            Some("e8552b77309853b11ecbfd5bb41c6008a1d73ba85cc1d793a9e43f7a102b4290")
        );
        assert_eq!(listed(sums, "hermitbox-bundle-linux-arm64.tar.gz"), None);
    }

    #[test]
    fn windows_paths_are_reached_under_mnt() {
        assert_eq!(
            wsl_path(Path::new(
                r"C:\Users\Fa Had\AppData\Local\dev.hermitbox.desktop\hermitbox-0.2.10"
            ))
            .as_deref(),
            Some("/mnt/c/Users/Fa Had/AppData/Local/dev.hermitbox.desktop/hermitbox-0.2.10")
        );
        assert_eq!(
            wsl_path(Path::new(r"\\?\D:\x")).as_deref(),
            Some("/mnt/d/x")
        );
        assert_eq!(wsl_path(Path::new("/home/a")), None);
    }

    #[test]
    fn a_quoted_word_survives_the_shell() {
        let out = std::process::Command::new("sh")
            .args(["-c", &format!("printf %s {}", quote("it's a $HOME"))])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "it's a $HOME");
    }

    /// The real download, about 560 MB: `cargo test --lib host::release -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn the_pinned_release_downloads_and_matches_its_sums() {
        let dir = tempfile::tempdir().unwrap();
        let seen = std::sync::Mutex::new(0u32);
        fetch(dir.path(), &|_| *seen.lock().unwrap() += 1)
            .await
            .unwrap();
        let bundle = bundle_name().unwrap();
        for name in ["SHA256SUMS", "VERSION", bundle, &format!("{bundle}.sig")] {
            assert!(dir.path().join(name).is_file(), "{name}");
        }
        assert!(*seen.lock().unwrap() > 10, "progress was reported");
    }

    #[test]
    fn this_release_pins_its_sums_and_lists_a_bundle_here() {
        assert_eq!(PINS.hermitbox.sums_sha256.len(), 64);
        assert!(PINS.hermitbox.sums.ends_with("/SHA256SUMS"));
        assert!(
            PINS.hermitbox
                .sums
                .contains(&format!("/v{}/", PINS.hermitbox.version))
        );
        assert!(bundle_name().is_some());
    }
}
