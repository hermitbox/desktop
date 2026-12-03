//! The exact versions and digests of everything the app downloads, read from `pins.json` at
//! build time, and the one function that downloads a pinned file, resuming through dropped and
//! stalled connections, and checks its SHA-256 before anything uses it. Not for deciding what to download; each layer does that.
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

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
    /// The release's SHA256SUMS, which names the host bundles' and signatures' digests.
    pub sums: String,
    pub sums_sha256: String,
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
    #[error("{url} sent nothing for {secs} s")]
    Stalled { url: String, secs: u64 },
    #[error("{url} ended after {got} of {want} bytes")]
    Short { url: String, got: u64, want: u64 },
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

impl FetchError {
    /// Whether trying again, from where the file stopped, could succeed.
    fn transient(&self) -> bool {
        match self {
            FetchError::Http { .. } | FetchError::Stalled { .. } | FetchError::Short { .. } => true,
            FetchError::Status { status, .. } => {
                // A refused range: what was kept is gone, and the next try starts again.
                status.is_server_error()
                    || *status == reqwest::StatusCode::TOO_MANY_REQUESTS
                    || *status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE
            }
            FetchError::Digest { .. } | FetchError::Io { .. } => false,
        }
    }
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

/// How long a download waits before giving up on a connection, and between tries.
#[derive(Clone, Copy, Debug)]
pub struct Patience {
    /// A connection that sends nothing for this long is dropped, and the download resumes.
    pub stall: Duration,
    /// The wait before the first retry; each retry in a row waits once more.
    pub pause: Duration,
    /// Tries in a row that add no byte before the download gives up.
    pub fruitless: u32,
}

/// The app's downloads: a minute of silence ends a connection; five tries in a row with nothing
/// new end the download.
pub const PATIENCE: Patience = Patience {
    stall: Duration::from_secs(60),
    pause: Duration::from_secs(2),
    fruitless: 5,
};

/// The SHA-256 of a file, read in pieces, or none if it can't be read.
async fn digest_of(path: &Path) -> Option<String> {
    use tokio::io::AsyncReadExt;
    let mut file = tokio::fs::File::open(path).await.ok()?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buffer).await.ok()?;
        if n == 0 {
            return Some(hex::encode(hasher.finalize()));
        }
        hasher.update(&buffer[..n]);
    }
}

/// Downloads `pin` to `dest` unless a file with the pinned digest is already there. A dropped,
/// stalled or failed connection resumes where the file stopped; the file appears at `dest` only
/// once its digest matched. `progress` hears bytes so far and the total, when known.
pub async fn fetch(
    pin: &Pinned,
    dest: &Path,
    progress: impl Fn(u64, Option<u64>),
) -> Result<(), FetchError> {
    fetch_with(pin, dest, progress, PATIENCE).await
}

pub async fn fetch_with(
    pin: &Pinned,
    dest: &Path,
    progress: impl Fn(u64, Option<u64>),
    patience: Patience,
) -> Result<(), FetchError> {
    let io = |source| FetchError::Io {
        path: dest.display().to_string(),
        source,
    };
    if digest_of(dest)
        .await
        .is_some_and(|d| d.eq_ignore_ascii_case(&pin.sha256))
    {
        return Ok(());
    }
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(io)?;
    }
    let partial = dest.with_extension("partial");
    let client = reqwest::Client::builder()
        .connect_timeout(patience.stall)
        .build()
        .map_err(|source| FetchError::Http {
            url: pin.url.clone(),
            source,
        })?;
    // A partial that is already whole (the app stopped before checking it) needs no request.
    let whole = size(&partial).await > 0
        && digest_of(&partial)
            .await
            .unwrap_or_default()
            .eq_ignore_ascii_case(&pin.sha256);
    let mut fruitless = 0;
    if !whole {
        loop {
            let before = size(&partial).await;
            match attempt(&client, pin, &partial, &progress, patience.stall).await {
                Ok(()) => break,
                Err(e) if e.transient() => {
                    fruitless = if size(&partial).await > before {
                        0
                    } else {
                        fruitless + 1
                    };
                    if fruitless >= patience.fruitless {
                        return Err(e);
                    }
                    tokio::time::sleep(patience.pause * fruitless.max(1)).await;
                }
                Err(e) => return Err(e),
            }
        }
    }
    let got = digest_of(&partial).await.unwrap_or_default();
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

async fn size(path: &Path) -> u64 {
    tokio::fs::metadata(path)
        .await
        .map(|m| m.len())
        .unwrap_or(0)
}

/// One connection: from where `partial` stopped when the server can resume, else from the start.
async fn attempt(
    client: &reqwest::Client,
    pin: &Pinned,
    partial: &Path,
    progress: &impl Fn(u64, Option<u64>),
    stall: Duration,
) -> Result<(), FetchError> {
    use futures_util::StreamExt;
    use reqwest::StatusCode;
    use tokio::io::AsyncWriteExt;
    let url = &pin.url;
    let io = |source| FetchError::Io {
        path: partial.display().to_string(),
        source,
    };
    let http = |source| FetchError::Http {
        url: url.clone(),
        source,
    };
    let stalled = || FetchError::Stalled {
        url: url.clone(),
        secs: stall.as_secs(),
    };
    let have = size(partial).await;
    let mut request = client.get(url);
    if have > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={have}-"));
    }
    let response = tokio::time::timeout(stall, request.send())
        .await
        .map_err(|_| stalled())?
        .map_err(http)?;
    let status = response.status();
    let resumed = status == StatusCode::PARTIAL_CONTENT && have > 0;
    if !status.is_success() {
        if status == StatusCode::RANGE_NOT_SATISFIABLE {
            // What was kept can't be resumed: start again, on the next try.
            let _ = tokio::fs::remove_file(partial).await;
        }
        return Err(FetchError::Status {
            url: url.clone(),
            status,
        });
    }
    let mut done = if resumed { have } else { 0 };
    let total = response.content_length().map(|n| n + done);
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(resumed)
        .truncate(!resumed)
        .open(partial)
        .await
        .map_err(io)?;
    progress(done, total);
    let mut stream = response.bytes_stream();
    loop {
        let chunk = match tokio::time::timeout(stall, stream.next()).await {
            Err(_) => return Err(stalled()),
            Ok(None) => break,
            Ok(Some(chunk)) => chunk.map_err(http)?,
        };
        file.write_all(&chunk).await.map_err(io)?;
        // One report per 8 MiB, not per chunk.
        if (done >> 23) != ((done + chunk.len() as u64) >> 23) {
            progress(done + chunk.len() as u64, total);
        }
        done += chunk.len() as u64;
    }
    file.flush().await.map_err(io)?;
    match total {
        Some(want) if done < want => Err(FetchError::Short {
            url: url.clone(),
            got: done,
            want,
        }),
        _ => Ok(()),
    }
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

    /// What the test server does with each connection, in turn.
    #[derive(Clone, Copy)]
    enum Turn {
        /// Promises the whole file, sends this many bytes, and hangs up.
        Cut(usize),
        /// Sends this many bytes and then nothing.
        Stall(usize),
        /// Serves the file, from the requested byte when asked.
        Serve,
        /// Refuses the requested range.
        Unsatisfiable,
    }

    const BODY_LEN: usize = 3 << 20;

    fn body() -> Vec<u8> {
        (0..BODY_LEN).map(|i| (i * 31 % 251) as u8).collect()
    }

    /// A server that plays `turns`, one per connection, and records each request's head.
    async fn server(turns: Vec<Turn>) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        let heads = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = heads.clone();
        tokio::spawn(async move {
            for turn in turns {
                let (mut socket, _) = listener.accept().await.unwrap();
                let seen = seen.clone();
                tokio::spawn(async move {
                    let body = body();
                    let mut head = vec![0u8; 4096];
                    let n = socket.read(&mut head).await.unwrap();
                    let head = String::from_utf8_lossy(&head[..n]).to_lowercase();
                    seen.lock().unwrap().push(head.clone());
                    let from = head
                        .lines()
                        .find_map(|l| l.strip_prefix("range: bytes="))
                        .and_then(|r| r.trim_end_matches('-').parse::<usize>().ok());
                    match turn {
                        Turn::Cut(n) | Turn::Stall(n) => {
                            let reply =
                                format!("HTTP/1.1 200 OK\r\ncontent-length: {BODY_LEN}\r\n\r\n");
                            socket.write_all(reply.as_bytes()).await.unwrap();
                            socket.write_all(&body[..n]).await.unwrap();
                            socket.flush().await.unwrap();
                            if let Turn::Stall(_) = turn {
                                tokio::time::sleep(Duration::from_secs(30)).await;
                            }
                        }
                        Turn::Unsatisfiable => {
                            let reply = "HTTP/1.1 416 Range Not Satisfiable\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
                            socket.write_all(reply.as_bytes()).await.unwrap();
                            socket.flush().await.unwrap();
                        }
                        Turn::Serve => {
                            let from = from.unwrap_or(0);
                            let status = if from > 0 {
                                "206 Partial Content"
                            } else {
                                "200 OK"
                            };
                            let reply = format!(
                                "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                                BODY_LEN - from
                            );
                            socket.write_all(reply.as_bytes()).await.unwrap();
                            socket.write_all(&body[from..]).await.unwrap();
                            socket.flush().await.unwrap();
                        }
                    }
                });
            }
        });
        (url, heads)
    }

    fn pin(url: String) -> Pinned {
        Pinned {
            url,
            sha256: hex::encode(Sha256::digest(body())),
        }
    }

    const QUICK: Patience = Patience {
        stall: Duration::from_millis(500),
        pause: Duration::from_millis(10),
        fruitless: 3,
    };

    #[tokio::test]
    async fn a_dropped_connection_resumes_where_it_stopped() {
        let (url, heads) = server(vec![Turn::Cut(1 << 20), Turn::Serve]).await;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("file");
        fetch_with(&pin(url), &dest, |_, _| {}, QUICK)
            .await
            .unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), body());
        let heads = heads.lock().unwrap();
        assert!(!heads[0].contains("range:"));
        assert!(
            heads[1].contains(&format!("range: bytes={}-", 1 << 20)),
            "{}",
            heads[1]
        );
    }

    #[tokio::test]
    async fn a_stalled_connection_is_dropped_and_resumed() {
        let (url, heads) = server(vec![Turn::Stall(1 << 20), Turn::Serve]).await;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("file");
        fetch_with(&pin(url), &dest, |_, _| {}, QUICK)
            .await
            .unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), body());
        assert!(heads.lock().unwrap()[1].contains("range: bytes="));
    }

    #[tokio::test]
    async fn a_refused_range_starts_again_from_the_first_byte() {
        let (url, heads) = server(vec![Turn::Unsatisfiable, Turn::Serve]).await;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("file");
        std::fs::write(dest.with_extension("partial"), vec![0u8; BODY_LEN + 1]).unwrap();
        fetch_with(&pin(url), &dest, |_, _| {}, QUICK)
            .await
            .unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), body());
        let heads = heads.lock().unwrap();
        assert!(heads[0].contains("range: bytes="));
        assert!(!heads[1].contains("range:"), "{}", heads[1]);
    }

    #[tokio::test]
    async fn a_whole_partial_is_kept_without_a_request() {
        let (url, heads) = server(vec![]).await;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("file");
        std::fs::write(dest.with_extension("partial"), body()).unwrap();
        fetch_with(&pin(url), &dest, |_, _| {}, QUICK)
            .await
            .unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), body());
        assert!(heads.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn tries_that_add_nothing_end_the_download() {
        let (url, _) = server(vec![Turn::Stall(0); 3]).await;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("file");
        let error = fetch_with(&pin(url), &dest, |_, _| {}, QUICK)
            .await
            .unwrap_err();
        assert!(matches!(error, FetchError::Stalled { .. }), "{error}");
        assert!(!dest.exists());
    }

    #[tokio::test]
    async fn a_file_that_does_not_match_its_pin_never_appears() {
        let (url, _) = server(vec![Turn::Serve]).await;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("file");
        let wrong = Pinned {
            url,
            sha256: "0".repeat(64),
        };
        let error = fetch_with(&wrong, &dest, |_, _| {}, QUICK)
            .await
            .unwrap_err();
        assert!(matches!(error, FetchError::Digest { .. }));
        assert!(!dest.exists() && !dest.with_extension("partial").exists());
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
