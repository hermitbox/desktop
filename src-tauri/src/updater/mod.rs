//! Self-updater for Hermitbox Desktop: checks `https://dl.hbx.sh/desktop/downloads.json` for a
//! newer semantic version, fetches this platform's package, verifies its ML-DSA-65 statement
//! against `keys/desktop-release.pem` and its SHA-512 digest before touching the installed app,
//! then installs and restarts. Not for upgrading `hermitbox` itself (`host` does that) or drawing
//! the window (`ui/` does that).
//!
//! Parts (`updater/`): `verify.rs`, `install.rs`.
pub mod install;
pub mod verify;

use futures_util::StreamExt;
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

pub use verify::UpdateChannel;

/// The production update feed (`infra/dl`).
pub const FEED_URL: &str = "https://dl.hbx.sh/desktop/downloads.json";
/// The opt-in nightly pre-release update feed (`infra/dl`).
pub const NIGHTLY_FEED_URL: &str = "https://dl.hbx.sh/desktop/nightly.json";
const CHANNEL_FILE: &str = "update-channel";

/// The committed ML-DSA-65 public key for desktop releases (`keys/desktop-release.pem`).
pub const RELEASE_KEY_PEM: &str = include_str!("../../../keys/desktop-release.pem");

const MAX_MANIFEST_BYTES: usize = 256 * 1024;
const MAX_STATEMENT_BYTES: usize = 4 * 1024;
const MAX_SIGNATURE_BYTES: usize = 16 * 1024;
const MAX_PACKAGE_BYTES: u64 = 512 * 1024 * 1024;

/// How long one read (the response's headers or the next piece of its body) may stall.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// The whole of a small request: the feed, a statement, a signature.
const SMALL_REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// The whole of the package download: 80 MB at about 25 kB/s, so a slow link finishes and a
/// trickling server cannot hold the updater open.
const PACKAGE_TIMEOUT: Duration = Duration::from_secs(60 * 60);

static STAGE_NONCE: AtomicU64 = AtomicU64::new(1);

/// Where the updater reads its feed, which public key it trusts, and which version is running.
#[derive(Clone, Debug)]
pub struct Source {
    pub feed_url: String,
    pub public_key_pem: String,
    pub current_version: String,
    pub channel: UpdateChannel,
}

impl Source {
    /// Feed configuration for `channel` on the production host using `CARGO_PKG_VERSION`.
    pub fn for_channel(channel: UpdateChannel) -> Self {
        let feed_url = match channel {
            UpdateChannel::Stable => FEED_URL,
            UpdateChannel::Nightly => NIGHTLY_FEED_URL,
        };
        Self {
            feed_url: feed_url.into(),
            public_key_pem: RELEASE_KEY_PEM.into(),
            current_version: env!("CARGO_PKG_VERSION").into(),
            channel,
        }
    }

    /// The one source the shipped application uses by default: `dl.hbx.sh`,
    /// `keys/desktop-release.pem`, and this build's `CARGO_PKG_VERSION`.
    pub fn production() -> Self {
        Self::for_channel(UpdateChannel::Stable)
    }
}

/// Reads the persisted update channel under `data_dir`, defaulting from the running build version.
pub fn read_channel(data_dir: &Path) -> UpdateChannel {
    match std::fs::read_to_string(data_dir.join(CHANNEL_FILE))
        .ok()
        .as_deref()
        .map(str::trim)
    {
        Some("nightly") => UpdateChannel::Nightly,
        Some("stable") => UpdateChannel::Stable,
        _ => UpdateChannel::default_for_version(env!("CARGO_PKG_VERSION")),
    }
}

/// Persists the chosen update channel under `data_dir` with owner-only directory creation.
pub fn write_channel(data_dir: &Path, channel: UpdateChannel) -> Result<(), UpdateError> {
    crate::make_dirs(data_dir, 0o700).map_err(|e| UpdateError::Io {
        what: format!("creating {}", data_dir.display()),
        source: e,
    })?;
    let label = match channel {
        UpdateChannel::Stable => "stable",
        UpdateChannel::Nightly => "nightly",
    };
    let path = data_dir.join(CHANNEL_FILE);
    let tmp = data_dir.join(format!("{CHANNEL_FILE}.{}.tmp", std::process::id()));
    if let Err(source) = std::fs::write(&tmp, format!("{label}\n")) {
        let _ = std::fs::remove_file(&tmp);
        return Err(UpdateError::Io {
            what: format!("writing {}", tmp.display()),
            source,
        });
    }
    if let Err(source) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(UpdateError::Io {
            what: format!("renaming {} to {}", tmp.display(), path.display()),
            source,
        });
    }
    Ok(())
}

/// One entry in `downloads.json`'s `files` array (`scripts/publish.sh`).
#[derive(Deserialize, Clone, Debug)]
pub struct ManifestFile {
    pub id: String,
    pub url: String,
    pub bytes: u64,
    pub sha512: String,
    pub statement: Option<String>,
    pub signature: Option<String>,
}

/// The release list served at `/desktop/downloads.json` (`scripts/publish.sh`).
#[derive(Deserialize, Clone, Debug)]
pub struct Manifest {
    pub version: String,
    pub files: Vec<ManifestFile>,
}

/// Result of checking `downloads.json` against the running build.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum UpdateStatus {
    UpToDate {
        current: String,
    },
    Available {
        current: String,
        version: String,
        target: String,
        bytes: u64,
    },
    Manual {
        current: String,
        version: String,
        target: String,
        url: String,
        reason: String,
    },
}

/// Progress reported to the window while downloading, verifying, and installing an update.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub step: &'static str,
    pub detail: String,
    pub done: Option<u64>,
    pub total: Option<u64>,
}

impl UpdateProgress {
    pub fn new(step: &'static str, detail: impl Into<String>) -> Self {
        Self {
            step,
            detail: detail.into(),
            done: None,
            total: None,
        }
    }
}

/// A downloaded package whose size, SHA-512, statement, and ML-DSA-65 signature all verified.
#[derive(Clone, Debug)]
pub struct VerifiedPackage {
    pub version: String,
    pub target: String,
    pub path: PathBuf,
    pub sha512: String,
    pub bytes: u64,
}

/// Outcome returned once the verified package has been installed and restart has been scheduled.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AppliedUpdate {
    pub version: String,
    pub target: String,
    pub sha512: String,
    pub bytes: u64,
}

/// Every refusal and failure carries a specific explanation; a refused check never installs.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("requesting {url}: {source}")]
    Http { url: String, source: reqwest::Error },
    #[error("{url} answered {status}")]
    Status { url: String, status: StatusCode },
    #[error("invalid downloads.json: {0}")]
    InvalidManifest(String),
    #[error("invalid {what} {value:?}: {reason}")]
    InvalidVersion {
        what: &'static str,
        value: String,
        reason: String,
    },
    #[error("refusing {url}: must be served from {expected}")]
    OriginRefused { url: String, expected: String },
    #[error("refusing {url}: updates require HTTPS")]
    InsecureScheme { url: String },
    #[error("downloads.json has no package for {target}")]
    NoTarget { target: String },
    #[error("downloads.json lists more than one package for {target}")]
    DuplicateTarget { target: String },
    #[error("already on {current} (feed lists {available})")]
    NotNewer { current: String, available: String },
    #[error("refusing {target}: release has no ML-DSA-65 statement and signature")]
    Unsigned { target: String },
    #[error("invalid release public key: {0}")]
    InvalidKey(String),
    #[error("refusing {target}: ML-DSA-65 signature is {got} bytes, expected {want}")]
    InvalidSignatureLength {
        target: String,
        got: usize,
        want: usize,
    },
    #[error(
        "refusing {target}: ML-DSA-65 signature did not verify against keys/desktop-release.pem"
    )]
    SignatureInvalid { target: String },
    #[error(
        "refusing {target}: signed statement does not match this release (expected {expected:?}, got {got:?})"
    )]
    StatementMismatch {
        target: String,
        expected: String,
        got: String,
    },
    #[error("refusing {target}: downloaded {got} bytes, downloads.json says {want}")]
    SizeMismatch { target: String, got: u64, want: u64 },
    #[error("refusing {target}: SHA-512 is {got}, downloads.json says {want}")]
    DigestMismatch {
        target: String,
        got: String,
        want: String,
    },
    #[error("{0}")]
    UnsupportedInstall(String),
    #[error("installing update: {0}")]
    Install(String),
    #[error("{what}: {source}")]
    Io {
        what: String,
        source: std::io::Error,
    },
}

/// The `downloads.json` file id for the given OS and CPU architecture (`scripts/publish.sh`).
pub fn target_id_for(os: &str, arch: &str) -> Result<&'static str, UpdateError> {
    match (os, arch) {
        ("linux", "x86_64") => Ok("linux-x86_64-appimage"),
        ("macos", "aarch64") => Ok("macos-aarch64-dmg"),
        ("macos", "x86_64") => Ok("macos-x86_64-dmg"),
        ("windows", "x86_64") => Ok("windows-x86_64-exe"),
        _ => Err(UpdateError::NoTarget {
            target: format!("{os}-{arch}"),
        }),
    }
}

/// The `downloads.json` file id for this build's platform.
pub fn target_id() -> Result<&'static str, UpdateError> {
    target_id_for(std::env::consts::OS, std::env::consts::ARCH)
}

fn package_extension(target: &str) -> &'static str {
    if target.ends_with("-appimage") {
        "AppImage"
    } else if target.ends_with("-dmg") {
        "dmg"
    } else if target.ends_with("-exe") {
        "exe"
    } else {
        "pkg"
    }
}

fn http_client() -> Result<reqwest::Client, UpdateError> {
    http_client_with(READ_TIMEOUT)
}

/// A client that follows no redirect and gives up on a connection, or on any one read, that stalls.
fn http_client_with(read_timeout: Duration) -> Result<reqwest::Client, UpdateError> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(read_timeout)
        .build()
        .map_err(|source| UpdateError::Http {
            url: FEED_URL.into(),
            source,
        })
}

async fn get_bounded(
    client: &reqwest::Client,
    url: &url::Url,
    max_bytes: usize,
    no_cache: bool,
) -> Result<Vec<u8>, UpdateError> {
    let mut req = client.get(url.as_str()).timeout(SMALL_REQUEST_TIMEOUT);
    if no_cache {
        req = req.header(reqwest::header::CACHE_CONTROL, "no-cache");
    }
    let response = req.send().await.map_err(|source| UpdateError::Http {
        url: url.to_string(),
        source,
    })?;
    let status = response.status();
    if !status.is_success() {
        return Err(UpdateError::Status {
            url: url.to_string(),
            status,
        });
    }
    let mut out = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|source| UpdateError::Http {
            url: url.to_string(),
            source,
        })?;
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err(UpdateError::InvalidManifest(format!(
                "{url} exceeded {max_bytes} bytes"
            )));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn pick_file<'a>(files: &'a [ManifestFile], target: &str) -> Result<&'a ManifestFile, UpdateError> {
    let mut matches = files.iter().filter(|f| f.id == target);
    let Some(file) = matches.next() else {
        return Err(UpdateError::NoTarget {
            target: target.into(),
        });
    };
    if matches.next().is_some() {
        return Err(UpdateError::DuplicateTarget {
            target: target.into(),
        });
    }
    Ok(file)
}

async fn fetch_manifest(
    client: &reqwest::Client,
    feed_url: &url::Url,
) -> Result<Manifest, UpdateError> {
    let bytes = get_bounded(client, feed_url, MAX_MANIFEST_BYTES, true).await?;
    serde_json::from_slice(&bytes)
        .map_err(|e| UpdateError::InvalidManifest(format!("parsing {}: {e}", feed_url)))
}

/// Checks `source.feed_url` for an eligible version for `source.channel`.
pub async fn check(source: &Source) -> Result<UpdateStatus, UpdateError> {
    let feed_url = verify::check_feed_url(&source.feed_url)?;
    let client = http_client()?;
    let manifest = match fetch_manifest(&client, &feed_url).await {
        Ok(manifest) => manifest,
        Err(UpdateError::Status {
            status: StatusCode::NOT_FOUND,
            ..
        }) if source.channel == UpdateChannel::Nightly => {
            return Ok(UpdateStatus::UpToDate {
                current: source.current_version.clone(),
            });
        }
        Err(e) => return Err(e),
    };
    if !verify::is_eligible(&source.current_version, &manifest.version, source.channel)? {
        return Ok(UpdateStatus::UpToDate {
            current: source.current_version.clone(),
        });
    }
    let target = target_id()?;
    let file = pick_file(&manifest.files, target)?;
    verify::check_same_origin(&feed_url, &file.url)?;
    if let Err(UpdateError::UnsupportedInstall(reason)) = install::detect_target() {
        return Ok(UpdateStatus::Manual {
            current: source.current_version.clone(),
            version: manifest.version,
            target: target.into(),
            url: file.url.clone(),
            reason,
        });
    }
    Ok(UpdateStatus::Available {
        current: source.current_version.clone(),
        version: manifest.version,
        target: target.into(),
        bytes: file.bytes,
    })
}

async fn stream_to_partial(
    client: &reqwest::Client,
    pkg_url: &url::Url,
    partial: &Path,
    version: &str,
    target: &str,
    expected_bytes: u64,
    report: &impl Fn(UpdateProgress),
) -> Result<String, UpdateError> {
    report(UpdateProgress {
        step: "download",
        detail: format!("Downloading Hermitbox {version}"),
        done: Some(0),
        total: Some(expected_bytes),
    });

    let response = client
        .get(pkg_url.as_str())
        .timeout(PACKAGE_TIMEOUT)
        .send()
        .await
        .map_err(|source| UpdateError::Http {
            url: pkg_url.to_string(),
            source,
        })?;
    let status = response.status();
    if !status.is_success() {
        return Err(UpdateError::Status {
            url: pkg_url.to_string(),
            status,
        });
    }

    let mut out = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(partial)
        .await
        .map_err(|source| UpdateError::Io {
            what: format!("creating {}", partial.display()),
            source,
        })?;
    let mut hasher = Sha512::new();
    let mut done = 0u64;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(c) => c,
            Err(source) => {
                drop(out);
                let _ = tokio::fs::remove_file(partial).await;
                return Err(UpdateError::Http {
                    url: pkg_url.to_string(),
                    source,
                });
            }
        };
        let next_done = done.saturating_add(chunk.len() as u64);
        if next_done > expected_bytes {
            drop(out);
            let _ = tokio::fs::remove_file(partial).await;
            return Err(UpdateError::SizeMismatch {
                target: target.into(),
                got: next_done,
                want: expected_bytes,
            });
        }
        hasher.update(&chunk);
        if let Err(source) = out.write_all(&chunk).await {
            drop(out);
            let _ = tokio::fs::remove_file(partial).await;
            return Err(UpdateError::Io {
                what: format!("writing {}", partial.display()),
                source,
            });
        }
        // Report roughly once per MiB.
        if (done >> 20) != (next_done >> 20) {
            report(UpdateProgress {
                step: "download",
                detail: format!("Downloading Hermitbox {version}"),
                done: Some(next_done),
                total: Some(expected_bytes),
            });
        }
        done = next_done;
    }
    if let Err(source) = out.flush().await {
        drop(out);
        let _ = tokio::fs::remove_file(partial).await;
        return Err(UpdateError::Io {
            what: format!("flushing {}", partial.display()),
            source,
        });
    }
    drop(out);

    if done != expected_bytes {
        let _ = tokio::fs::remove_file(partial).await;
        return Err(UpdateError::SizeMismatch {
            target: target.into(),
            got: done,
            want: expected_bytes,
        });
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Downloads this platform's newer release into `stage_dir`, verifying its ML-DSA-65 statement
/// against `source.public_key_pem` and its size and SHA-512 before returning. Any refusal deletes
/// partial files and never touches the installed app.
pub async fn download_and_verify(
    source: &Source,
    stage_dir: &Path,
    report: impl Fn(UpdateProgress),
) -> Result<VerifiedPackage, UpdateError> {
    let feed_url = verify::check_feed_url(&source.feed_url)?;
    let client = http_client()?;

    report(UpdateProgress::new(
        "check",
        "Checking dl.hbx.sh for a newer version",
    ));
    let manifest = fetch_manifest(&client, &feed_url).await?;
    if !verify::is_eligible(&source.current_version, &manifest.version, source.channel)? {
        return Err(UpdateError::NotNewer {
            current: source.current_version.clone(),
            available: manifest.version,
        });
    }

    let target = target_id()?;
    let file = pick_file(&manifest.files, target)?;
    let pkg_url = verify::check_same_origin(&feed_url, &file.url)?;
    let expected_sha512 = verify::normalize_sha512(target, &file.sha512)?;
    if file.bytes == 0 || file.bytes > MAX_PACKAGE_BYTES {
        return Err(UpdateError::InvalidManifest(format!(
            "{target}: size {} is outside 1..={MAX_PACKAGE_BYTES}",
            file.bytes
        )));
    }

    let (Some(stmt_raw), Some(sig_raw)) = (
        file.statement.as_deref().filter(|s| !s.is_empty()),
        file.signature.as_deref().filter(|s| !s.is_empty()),
    ) else {
        return Err(UpdateError::Unsigned {
            target: target.into(),
        });
    };
    let stmt_url = verify::check_same_origin(&feed_url, stmt_raw)?;
    let sig_url = verify::check_same_origin(&feed_url, sig_raw)?;

    // Verify the tiny statement and ML-DSA-65 signature first so forged or unsigned manifests are
    // refused before downloading the full package.
    report(UpdateProgress::new(
        "verify-statement",
        format!("Verifying ML-DSA-65 statement for {}", manifest.version),
    ));
    let statement_bytes = get_bounded(&client, &stmt_url, MAX_STATEMENT_BYTES, false).await?;
    let signature_bytes = get_bounded(&client, &sig_url, MAX_SIGNATURE_BYTES, false).await?;
    verify::verify_statement(
        &source.public_key_pem,
        &statement_bytes,
        &signature_bytes,
        &manifest.version,
        target,
        &expected_sha512,
    )?;

    crate::make_dirs(stage_dir, 0o700).map_err(|e| UpdateError::Io {
        what: format!("creating {}", stage_dir.display()),
        source: e,
    })?;
    remove_stale_packages(stage_dir);
    let pid = std::process::id();
    let nonce = STAGE_NONCE.fetch_add(1, Ordering::Relaxed);
    let partial = stage_dir.join(format!("download-{pid}-{nonce}.part"));
    let final_path = stage_dir.join(format!(
        "Hermitbox-{}-{target}-{pid}-{nonce}.{}",
        manifest.version,
        package_extension(target)
    ));

    let computed_sha512 = stream_to_partial(
        &client,
        &pkg_url,
        &partial,
        &manifest.version,
        target,
        file.bytes,
        &report,
    )
    .await?;

    report(UpdateProgress::new(
        "verify-digest",
        format!("Checking SHA-512 of Hermitbox {}", manifest.version),
    ));
    if computed_sha512 != expected_sha512 {
        let _ = tokio::fs::remove_file(&partial).await;
        return Err(UpdateError::DigestMismatch {
            target: target.into(),
            got: computed_sha512,
            want: expected_sha512,
        });
    }

    // Re-bind the computed on-disk digest against the verified ML-DSA-65 statement.
    if let Err(err) = verify::verify_statement(
        &source.public_key_pem,
        &statement_bytes,
        &signature_bytes,
        &manifest.version,
        target,
        &computed_sha512,
    ) {
        let _ = tokio::fs::remove_file(&partial).await;
        return Err(err);
    }

    if let Err(source) = tokio::fs::rename(&partial, &final_path).await {
        let _ = tokio::fs::remove_file(&partial).await;
        return Err(UpdateError::Io {
            what: format!("staging {}", final_path.display()),
            source,
        });
    }

    Ok(VerifiedPackage {
        version: manifest.version,
        target: target.into(),
        path: final_path,
        sha512: computed_sha512,
        bytes: file.bytes,
    })
}

/// Packages and partial downloads an earlier run left in `stage_dir` (it stopped before
/// installing, or crashed). The caller holds the app's one update lock, so none is in use.
fn remove_stale_packages(stage_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(stage_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let is_file = entry.file_type().is_ok_and(|t| t.is_file());
        if is_file && (name.starts_with("download-") || name.starts_with("Hermitbox-")) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Installs a verified package, removing it from the stage when installing fails, so a refused or
/// failed install leaves nothing behind.
fn install_verified(
    verified: &VerifiedPackage,
    target: &install::InstallTarget,
    data_dir: &Path,
    relaunch_args: &[String],
) -> Result<(), UpdateError> {
    let result = install::install_and_restart(
        &verified.path,
        &verified.sha512,
        target,
        data_dir,
        relaunch_args,
    );
    if result.is_err() {
        let _ = std::fs::remove_file(&verified.path);
    }
    result
}

/// Checks the install target, downloads and verifies the update, installs it, and schedules a
/// restart once the caller exits.
pub async fn apply(
    source: &Source,
    data_dir: &Path,
    relaunch_args: &[String],
    report: impl Fn(UpdateProgress),
) -> Result<AppliedUpdate, UpdateError> {
    let install_target = install::detect_target()?;
    let verified = download_and_verify(source, &data_dir.join("updates"), &report).await?;
    report(UpdateProgress::new(
        "install",
        format!("Installing Hermitbox {}", verified.version),
    ));
    install_verified(&verified, &install_target, data_dir, relaunch_args)?;
    report(UpdateProgress::new(
        "restart",
        format!("Restarting into Hermitbox {}", verified.version),
    ));
    Ok(AppliedUpdate {
        version: verified.version,
        target: verified.target,
        sha512: verified.sha512,
        bytes: verified.bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ml_dsa::{Keypair, MlDsa65, Seed, SigningKey};
    use serde_json::json;
    use spki::EncodePublicKey;
    use std::collections::HashMap;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    struct FixtureServer {
        base: String,
        handle: tokio::task::JoinHandle<()>,
    }

    impl Drop for FixtureServer {
        fn drop(&mut self) {
            self.handle.abort();
        }
    }

    async fn serve(routes: HashMap<String, (u16, Vec<u8>)>) -> FixtureServer {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let routes = Arc::new(routes);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let routes = Arc::clone(&routes);
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let Ok(n) = sock.read(&mut buf).await else {
                        return;
                    };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let (status, body) = routes
                        .get(path)
                        .cloned()
                        .unwrap_or((404, b"not found".to_vec()));
                    let header = format!(
                        "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(header.as_bytes()).await;
                    let _ = sock.write_all(&body).await;
                });
            }
        });
        FixtureServer {
            base: format!("http://{addr}"),
            handle,
        }
    }

    fn keypair(seed_byte: u8) -> (SigningKey<MlDsa65>, String) {
        let sk = SigningKey::<MlDsa65>::from_seed(&Seed::from([seed_byte; 32]));
        let pem = sk
            .verifying_key()
            .to_public_key_pem(spki::der::pem::LineEnding::LF)
            .unwrap();
        (sk, pem)
    }

    fn sign_statement(sk: &SigningKey<MlDsa65>, statement: &[u8]) -> Vec<u8> {
        sk.expanded_key()
            .sign_deterministic(statement, &[])
            .unwrap()
            .encode()
            .to_vec()
    }

    #[test]
    fn target_ids_match_publish_script() {
        assert_eq!(
            target_id_for("linux", "x86_64").unwrap(),
            "linux-x86_64-appimage"
        );
        assert_eq!(
            target_id_for("macos", "aarch64").unwrap(),
            "macos-aarch64-dmg"
        );
        assert_eq!(
            target_id_for("macos", "x86_64").unwrap(),
            "macos-x86_64-dmg"
        );
        assert_eq!(
            target_id_for("windows", "x86_64").unwrap(),
            "windows-x86_64-exe"
        );
        assert!(target_id_for("freebsd", "x86_64").is_err());
    }

    #[tokio::test]
    async fn valid_signed_update_downloads_and_verifies() {
        let target = target_id().unwrap();
        let (sk, pem) = keypair(11);
        let payload = b"hermitbox-desktop-package-bytes".to_vec();
        let sha = hex::encode(Sha512::digest(&payload));
        let stmt = verify::expected_statement("0.2.0", target, &sha).into_bytes();
        let sig = sign_statement(&sk, &stmt);

        let mut routes: HashMap<String, (u16, Vec<u8>)> = HashMap::new();
        let server_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let real_addr = server_listener.local_addr().unwrap();
        let base = format!("http://{real_addr}");
        let manifest = json!({
            "version": "0.2.0",
            "files": [{
                "id": target,
                "url": format!("{base}/desktop/0.2.0/pkg"),
                "bytes": payload.len(),
                "sha512": sha,
                "statement": format!("{base}/desktop/0.2.0/pkg.statement"),
                "signature": format!("{base}/desktop/0.2.0/pkg.statement.sig"),
            }]
        });
        routes.insert(
            "/desktop/downloads.json".into(),
            (200, serde_json::to_vec(&manifest).unwrap()),
        );
        routes.insert("/desktop/0.2.0/pkg".into(), (200, payload.clone()));
        routes.insert("/desktop/0.2.0/pkg.statement".into(), (200, stmt));
        routes.insert("/desktop/0.2.0/pkg.statement.sig".into(), (200, sig));
        let routes = Arc::new(routes);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = server_listener.accept().await else {
                    break;
                };
                let routes = Arc::clone(&routes);
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let Ok(n) = sock.read(&mut buf).await else {
                        return;
                    };
                    let path = String::from_utf8_lossy(&buf[..n])
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/")
                        .to_owned();
                    let (status, body) = routes
                        .get(&path)
                        .cloned()
                        .unwrap_or((404, b"not found".to_vec()));
                    let header = format!(
                        "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(header.as_bytes()).await;
                    let _ = sock.write_all(&body).await;
                });
            }
        });

        let source = Source {
            feed_url: format!("{base}/desktop/downloads.json"),
            public_key_pem: pem,
            current_version: "0.1.3".into(),
            channel: UpdateChannel::Stable,
        };
        let dir = tempfile::tempdir().unwrap();
        let verified = download_and_verify(&source, dir.path(), |_| {})
            .await
            .unwrap();
        assert_eq!(verified.version, "0.2.0");
        assert_eq!(verified.sha512, sha);
        assert_eq!(std::fs::read(&verified.path).unwrap(), payload);
        handle.abort();
    }

    async fn run_refusal(
        mutate: impl FnOnce(&str, &str, &SigningKey<MlDsa65>, &mut HashMap<String, (u16, Vec<u8>)>),
    ) -> UpdateError {
        let target = target_id().unwrap();
        let (sk, pem) = keypair(22);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let payload = b"good-package-bytes".to_vec();
        let sha = hex::encode(Sha512::digest(&payload));
        let stmt = verify::expected_statement("0.2.0", target, &sha).into_bytes();
        let sig = sign_statement(&sk, &stmt);
        let manifest = json!({
            "version": "0.2.0",
            "files": [{
                "id": target,
                "url": format!("{base}/pkg"),
                "bytes": payload.len(),
                "sha512": sha,
                "statement": format!("{base}/pkg.statement"),
                "signature": format!("{base}/pkg.statement.sig"),
            }]
        });
        let mut routes = HashMap::new();
        routes.insert(
            "/downloads.json".into(),
            (200, serde_json::to_vec(&manifest).unwrap()),
        );
        routes.insert("/pkg".into(), (200, payload));
        routes.insert("/pkg.statement".into(), (200, stmt));
        routes.insert("/pkg.statement.sig".into(), (200, sig));
        mutate(&base, target, &sk, &mut routes);

        let routes = Arc::new(routes);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let routes = Arc::clone(&routes);
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let Ok(n) = sock.read(&mut buf).await else {
                        return;
                    };
                    let path = String::from_utf8_lossy(&buf[..n])
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/")
                        .to_owned();
                    let (status, body) = routes
                        .get(&path)
                        .cloned()
                        .unwrap_or((404, b"not found".to_vec()));
                    let header = format!(
                        "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(header.as_bytes()).await;
                    let _ = sock.write_all(&body).await;
                });
            }
        });

        let source = Source {
            feed_url: format!("{base}/downloads.json"),
            public_key_pem: pem,
            current_version: "0.1.3".into(),
            channel: UpdateChannel::Stable,
        };
        let dir = tempfile::tempdir().unwrap();
        let err = download_and_verify(&source, dir.path(), |_| {})
            .await
            .unwrap_err();
        // A refused check must leave no staged package behind.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        handle.abort();
        err
    }

    #[tokio::test]
    async fn tampered_package_digest_is_refused_and_cleaned_up() {
        let err = run_refusal(|_, _, _, routes| {
            routes.insert("/pkg".into(), (200, b"EVIL-package-bytes".to_vec()));
        })
        .await;
        assert!(matches!(err, UpdateError::DigestMismatch { .. }), "{err}");
    }

    #[tokio::test]
    async fn oversized_package_is_refused_and_cleaned_up() {
        let err = run_refusal(|_, _, _, routes| {
            routes.insert("/pkg".into(), (200, b"good-package-bytes-EXTRA".to_vec()));
        })
        .await;
        assert!(matches!(err, UpdateError::SizeMismatch { .. }), "{err}");
    }

    #[tokio::test]
    async fn bad_signature_is_refused() {
        let err = run_refusal(|_, _, _, routes| {
            let sig = &mut routes.get_mut("/pkg.statement.sig").unwrap().1;
            sig[10] ^= 0xff;
        })
        .await;
        assert!(matches!(err, UpdateError::SignatureInvalid { .. }), "{err}");
    }

    #[tokio::test]
    async fn unsigned_manifest_is_refused() {
        let err = run_refusal(|base, target, _, routes| {
            let payload = &routes["/pkg"].1;
            let sha = hex::encode(Sha512::digest(payload));
            let manifest = json!({
                "version": "0.2.0",
                "files": [{
                    "id": target,
                    "url": format!("{base}/pkg"),
                    "bytes": payload.len(),
                    "sha512": sha,
                }]
            });
            routes.insert(
                "/downloads.json".into(),
                (200, serde_json::to_vec(&manifest).unwrap()),
            );
        })
        .await;
        assert!(matches!(err, UpdateError::Unsigned { .. }), "{err}");
    }

    #[tokio::test]
    async fn statement_for_wrong_version_is_refused() {
        let err = run_refusal(|_, target, sk, routes| {
            let sha = hex::encode(Sha512::digest(&routes["/pkg"].1));
            let wrong_stmt = verify::expected_statement("0.2.1", target, &sha).into_bytes();
            let sig = sign_statement(sk, &wrong_stmt);
            routes.insert("/pkg.statement".into(), (200, wrong_stmt));
            routes.insert("/pkg.statement.sig".into(), (200, sig));
        })
        .await;
        assert!(
            matches!(err, UpdateError::StatementMismatch { .. }),
            "{err}"
        );
    }

    #[tokio::test]
    async fn off_origin_package_url_is_refused() {
        let err = run_refusal(|base, target, _, routes| {
            let payload = &routes["/pkg"].1;
            let sha = hex::encode(Sha512::digest(payload));
            let manifest = json!({
                "version": "0.2.0",
                "files": [{
                    "id": target,
                    "url": "https://evil.example/pkg",
                    "bytes": payload.len(),
                    "sha512": sha,
                    "statement": format!("{base}/pkg.statement"),
                    "signature": format!("{base}/pkg.statement.sig"),
                }]
            });
            routes.insert(
                "/downloads.json".into(),
                (200, serde_json::to_vec(&manifest).unwrap()),
            );
        })
        .await;
        assert!(matches!(err, UpdateError::OriginRefused { .. }), "{err}");
    }

    /// A server that accepts the connection, reads the request and sends `head` (maybe nothing),
    /// then never sends another byte.
    async fn stalling_server(head: &'static [u8]) -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let _ = sock.read(&mut buf).await;
                    let _ = sock.write_all(head).await;
                    tokio::time::sleep(Duration::from_secs(3600)).await;
                    drop(sock);
                });
            }
        });
        (base, handle)
    }

    #[tokio::test]
    async fn a_server_that_stalls_is_given_up_on() {
        let client = http_client_with(Duration::from_millis(300)).unwrap();
        for head in [
            &b""[..],
            &b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\npartial"[..],
        ] {
            let (base, handle) = stalling_server(head).await;
            let url = url::Url::parse(&format!("{base}/downloads.json")).unwrap();
            let started = std::time::Instant::now();
            let err = get_bounded(&client, &url, MAX_MANIFEST_BYTES, false)
                .await
                .unwrap_err();
            assert!(matches!(err, UpdateError::Http { .. }), "{err}");
            assert!(started.elapsed() < Duration::from_secs(5), "{err}");
            handle.abort();
        }
    }

    #[test]
    fn a_failed_install_removes_the_staged_package() {
        let dir = tempfile::tempdir().unwrap();
        let staged = dir.path().join("Hermitbox-9.9.9-pkg");
        std::fs::write(&staged, b"package").unwrap();
        let verified = VerifiedPackage {
            version: "9.9.9".into(),
            target: "t".into(),
            path: staged.clone(),
            sha512: hex::encode(Sha512::digest(b"package")),
            bytes: 7,
        };
        // A target that is not this platform's kind, or a directory where the AppImage should be:
        // installing refuses either way.
        let target = if cfg!(target_os = "linux") {
            install::InstallTarget::AppImage(dir.path().to_path_buf())
        } else {
            install::InstallTarget::AppImage(dir.path().join("none"))
        };
        assert!(install_verified(&verified, &target, dir.path(), &[]).is_err());
        assert!(!staged.exists(), "the staged package must be removed");
    }

    #[test]
    fn stale_packages_from_an_earlier_run_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["download-1-1.part", "Hermitbox-0.2.0-t-1-1.AppImage"] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        std::fs::write(dir.path().join("install.log"), b"kept").unwrap();
        remove_stale_packages(dir.path());
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(left, ["install.log"]);
    }

    #[tokio::test]
    async fn same_or_older_version_reports_up_to_date() {
        let srv = serve(HashMap::from([(
            "/downloads.json".into(),
            (
                200,
                serde_json::to_vec(&json!({ "version": "0.1.3", "files": [] })).unwrap(),
            ),
        )]))
        .await;
        let source = Source {
            feed_url: format!("{}/downloads.json", srv.base),
            public_key_pem: RELEASE_KEY_PEM.into(),
            current_version: "0.1.3".into(),
            channel: UpdateChannel::Stable,
        };
        assert_eq!(
            check(&source).await.unwrap(),
            UpdateStatus::UpToDate {
                current: "0.1.3".into()
            }
        );
    }

    #[tokio::test]
    async fn nightly_404_reports_up_to_date_and_stable_skips_prereleases() {
        let srv = serve(HashMap::from([(
            "/desktop/downloads.json".into(),
            (
                200,
                serde_json::to_vec(&json!({ "version": "0.2.0-nightly.20261208.1", "files": [] }))
                    .unwrap(),
            ),
        )]))
        .await;
        let nightly_missing = Source {
            feed_url: format!("{}/desktop/nightly.json", srv.base),
            public_key_pem: RELEASE_KEY_PEM.into(),
            current_version: "0.1.7".into(),
            channel: UpdateChannel::Nightly,
        };
        assert_eq!(
            check(&nightly_missing).await.unwrap(),
            UpdateStatus::UpToDate {
                current: "0.1.7".into()
            }
        );
        let stable_sees_pre = Source {
            feed_url: format!("{}/desktop/downloads.json", srv.base),
            public_key_pem: RELEASE_KEY_PEM.into(),
            current_version: "0.1.7".into(),
            channel: UpdateChannel::Stable,
        };
        assert_eq!(
            check(&stable_sees_pre).await.unwrap(),
            UpdateStatus::UpToDate {
                current: "0.1.7".into()
            }
        );
    }

    #[test]
    fn channel_preference_defaults_and_persists() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            read_channel(dir.path()),
            UpdateChannel::default_for_version(env!("CARGO_PKG_VERSION"))
        );
        write_channel(dir.path(), UpdateChannel::Nightly).unwrap();
        assert_eq!(read_channel(dir.path()), UpdateChannel::Nightly);
        write_channel(dir.path(), UpdateChannel::Stable).unwrap();
        assert_eq!(read_channel(dir.path()), UpdateChannel::Stable);
    }
}
