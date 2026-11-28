//! The exact versions and digests of everything the app downloads, read from `pins.json` at
//! build time, and the one function that downloads a pinned file and checks its SHA-256 before
//! anything uses it. Not for deciding what to download; each layer does that.
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::LazyLock;

#[derive(Deserialize, Clone, Debug)]
pub struct Pinned {
    pub url: String,
    pub sha256: String,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Hermitbox {
    pub version: String,
    pub installer: String,
    pub installer_sha256: String,
}

#[derive(Deserialize, Debug)]
pub struct Lima {
    pub version: String,
    #[serde(rename = "darwin-aarch64")]
    pub darwin_aarch64: Pinned,
    #[serde(rename = "darwin-x86_64")]
    pub darwin_x86_64: Pinned,
}

#[derive(Deserialize, Debug)]
pub struct ByArch {
    pub aarch64: Option<Pinned>,
    pub x86_64: Option<Pinned>,
}

impl ByArch {
    /// The file for the machine this build runs on.
    pub fn here(&self) -> Option<&Pinned> {
        match std::env::consts::ARCH {
            "aarch64" => self.aarch64.as_ref(),
            "x86_64" => self.x86_64.as_ref(),
            _ => None,
        }
    }
}

#[derive(Deserialize, Debug)]
pub struct Pins {
    pub hermitbox: Hermitbox,
    pub lima: Lima,
    pub guest: ByArch,
    pub wsl: ByArch,
}

pub static PINS: LazyLock<Pins> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../pins.json")).expect("pins.json is valid")
});

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("downloading {url}: {source}")]
    Http { url: String, source: reqwest::Error },
    #[error("{url} answered {status}")]
    Status {
        url: String,
        status: reqwest::StatusCode,
    },
    #[error("{url} has SHA-256 {got}, but this build pins {want}")]
    Digest {
        url: String,
        got: String,
        want: String,
    },
    #[error("writing {path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
}

/// Checks bytes against a pinned digest.
pub fn check(url: &str, bytes: &[u8], want: &str) -> Result<(), FetchError> {
    let got = hex::encode(Sha256::digest(bytes));
    if got.eq_ignore_ascii_case(want) {
        Ok(())
    } else {
        Err(FetchError::Digest {
            url: url.into(),
            got,
            want: want.into(),
        })
    }
}

/// Downloads `pin` to `dest` unless a file with the pinned digest is already there. The file
/// appears at `dest` only once its digest matched.
pub async fn fetch(
    pin: &Pinned,
    dest: &Path,
    progress: impl Fn(u64, Option<u64>),
) -> Result<(), FetchError> {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;
    let io = |source| FetchError::Io {
        path: dest.display().to_string(),
        source,
    };
    if let Ok(existing) = tokio::fs::read(dest).await
        && check(&pin.url, &existing, &pin.sha256).is_ok()
    {
        return Ok(());
    }
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(io)?;
    }
    let http = |source| FetchError::Http {
        url: pin.url.clone(),
        source,
    };
    let response = reqwest::get(&pin.url).await.map_err(http)?;
    if !response.status().is_success() {
        return Err(FetchError::Status {
            url: pin.url.clone(),
            status: response.status(),
        });
    }
    let total = response.content_length();
    let partial = dest.with_extension("partial");
    let mut file = tokio::fs::File::create(&partial).await.map_err(io)?;
    let mut hasher = Sha256::new();
    let mut done = 0u64;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(http)?;
        hasher.update(&chunk);
        file.write_all(&chunk).await.map_err(io)?;
        // One report per 8 MiB, not per chunk.
        if (done >> 23) != ((done + chunk.len() as u64) >> 23) {
            progress(done + chunk.len() as u64, total);
        }
        done += chunk.len() as u64;
    }
    file.flush().await.map_err(io)?;
    drop(file);
    let got = hex::encode(hasher.finalize());
    if !got.eq_ignore_ascii_case(&pin.sha256) {
        let _ = tokio::fs::remove_file(&partial).await;
        return Err(FetchError::Digest {
            url: pin.url.clone(),
            got,
            want: pin.sha256.clone(),
        });
    }
    tokio::fs::rename(&partial, dest).await.map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_parse_and_name_https_sources() {
        let pins = &*PINS;
        assert!(pins.hermitbox.installer.starts_with("https://"));
        for pin in [&pins.lima.darwin_aarch64, &pins.lima.darwin_x86_64] {
            assert!(pin.url.starts_with("https://") && pin.sha256.len() == 64);
        }
        assert!(pins.wsl.x86_64.is_some() && pins.guest.aarch64.is_some());
    }

    #[test]
    fn a_wrong_digest_is_refused() {
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert!(check("u", b"", empty).is_ok());
        assert!(matches!(
            check("u", b"x", empty),
            Err(FetchError::Digest { .. })
        ));
    }
}
