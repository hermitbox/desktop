//! The window's `fetch` to hermitbox's public API. The SDK in the window sends every request here;
//! this side adds the project key, which never enters the window, and sends the request to this
//! machine's hermitbox only. Responses stream back over a channel, so `follow` streams (events,
//! metrics, logs) arrive as they are written. Not an API of its own: the paths are hermitbox's.
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::ipc::Channel;
use tokio::task::AbortHandle;

/// The key the window's SDK is given in place of the real one.
pub const PLACEHOLDER_KEY: &str = "held-by-hermitbox-desktop";

#[derive(Deserialize, Debug)]
pub struct ApiRequest {
    pub id: u64,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// Base64, so any bytes cross the bridge unchanged.
    pub body: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ApiEvent {
    Head {
        status: u16,
        headers: Vec<(String, String)>,
    },
    Chunk {
        data: String,
    },
    End,
    Error {
        message: String,
    },
}

#[derive(Default)]
pub struct Streams(Mutex<HashMap<u64, AbortHandle>>);

impl Streams {
    pub fn abort(&self, id: u64) {
        if let Some(handle) = self.0.lock().unwrap().remove(&id) {
            handle.abort();
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Refusal {
    OtherHost,
    BadMethod,
}

/// Which credential a request carries: the project key for `/v1/`, or the sandbox token the
/// window already holds for an agent path (`/sandboxes/<id>/_hermitbox/…`). Anything that is not
/// this machine's hermitbox is refused, so the key goes nowhere else.
pub fn authorize(
    base: &str,
    url: &str,
    method: &str,
    headers: &mut Vec<(String, String)>,
    key: &str,
) -> Result<(), Refusal> {
    let base = base.trim_end_matches('/');
    let rest = url.strip_prefix(base).ok_or(Refusal::OtherHost)?;
    if !(rest.starts_with('/') || rest.is_empty()) {
        return Err(Refusal::OtherHost);
    }
    if !matches!(method, "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD") {
        return Err(Refusal::BadMethod);
    }
    headers.retain(|(name, _)| !name.eq_ignore_ascii_case("host"));
    let placeholder = format!("Bearer {PLACEHOLDER_KEY}");
    for (name, value) in headers.iter_mut() {
        if name.eq_ignore_ascii_case("authorization") && *value == placeholder {
            if rest.starts_with("/v1/") {
                *value = format!("Bearer {key}");
            } else {
                headers.retain(|(n, _)| !n.eq_ignore_ascii_case("authorization"));
                break;
            }
        }
    }
    Ok(())
}

pub async fn send(
    client: reqwest::Client,
    base: String,
    key: String,
    mut request: ApiRequest,
    channel: Channel<ApiEvent>,
    streams: &Streams,
) {
    let id = request.id;
    let method = request.method.to_ascii_uppercase();
    if let Err(refusal) = authorize(&base, &request.url, &method, &mut request.headers, &key) {
        let _ = channel.send(ApiEvent::Error {
            message: format!("refused: {refusal:?}"),
        });
        return;
    }
    let body = match request
        .body
        .as_deref()
        .map(|b| STANDARD.decode(b))
        .transpose()
    {
        Ok(body) => body,
        Err(e) => {
            let _ = channel.send(ApiEvent::Error {
                message: format!("body: {e}"),
            });
            return;
        }
    };
    let task = tokio::spawn(async move {
        let mut builder =
            client.request(method.parse().unwrap_or(reqwest::Method::GET), &request.url);
        for (name, value) in &request.headers {
            builder = builder.header(name, value);
        }
        if let Some(body) = body {
            builder = builder.body(body);
        }
        let response = match builder.send().await {
            Ok(r) => r,
            Err(e) => {
                let _ = channel.send(ApiEvent::Error {
                    message: e.to_string(),
                });
                return;
            }
        };
        let headers = response
            .headers()
            .iter()
            .filter_map(|(n, v)| v.to_str().ok().map(|v| (n.to_string(), v.to_owned())))
            .collect();
        let _ = channel.send(ApiEvent::Head {
            status: response.status().as_u16(),
            headers,
        });
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(bytes) => {
                    if channel
                        .send(ApiEvent::Chunk {
                            data: STANDARD.encode(&bytes),
                        })
                        .is_err()
                    {
                        return;
                    }
                }
                Err(e) => {
                    let _ = channel.send(ApiEvent::Error {
                        message: e.to_string(),
                    });
                    return;
                }
            }
        }
        let _ = channel.send(ApiEvent::End);
    });
    streams.0.lock().unwrap().insert(id, task.abort_handle());
    let _ = task.await;
    streams.0.lock().unwrap().remove(&id);
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &str = "http://127.0.0.1:7331";

    fn bearer(h: &[(String, String)]) -> Option<&str> {
        h.iter()
            .find(|(n, _)| n == "authorization")
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn the_key_replaces_the_placeholder_on_the_public_api_only() {
        let mut h = vec![("authorization".into(), format!("Bearer {PLACEHOLDER_KEY}"))];
        authorize(BASE, &format!("{BASE}/v1/sandboxes"), "GET", &mut h, "k").unwrap();
        assert_eq!(bearer(&h), Some("Bearer k"));

        let mut h = vec![("authorization".into(), format!("Bearer {PLACEHOLDER_KEY}"))];
        authorize(
            BASE,
            &format!("{BASE}/sandboxes/s/ports/80/"),
            "GET",
            &mut h,
            "k",
        )
        .unwrap();
        assert_eq!(bearer(&h), None);
    }

    #[test]
    fn a_sandbox_token_passes_unchanged() {
        let mut h = vec![("authorization".into(), "Bearer sandbox-token".into())];
        authorize(
            BASE,
            &format!("{BASE}/sandboxes/s/_hermitbox/ports"),
            "POST",
            &mut h,
            "k",
        )
        .unwrap();
        assert_eq!(bearer(&h), Some("Bearer sandbox-token"));
    }

    #[test]
    fn other_hosts_never_see_the_key() {
        for url in [
            "http://127.0.0.1:73310/v1/x",
            "http://evil.example/v1/x",
            "http://127.0.0.1:7331.evil/v1/x",
        ] {
            let mut h = vec![("authorization".into(), format!("Bearer {PLACEHOLDER_KEY}"))];
            assert_eq!(
                authorize(BASE, url, "GET", &mut h, "k"),
                Err(Refusal::OtherHost),
                "{url}"
            );
        }
    }
}
