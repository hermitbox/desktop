//! `hermitbox-desktop --self-test <report.json>`: the window's path without the window, for CI on
//! every platform. It runs the same code the window does (bring hermitbox up through this
//! platform's layer, then the public API, the sandbox's terminal and a preview through the same
//! proxy rules, then connecting an agent), measures each step, and writes a JSON report. It exits
//! non-zero on the first failure. Not a test of the window's drawing.
use crate::agents::{self, Agent};
use crate::host::{self, Layer, Progress};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

struct Api {
    http: reqwest::Client,
    base: String,
    key: String,
}

impl Api {
    async fn call(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, String> {
        let mut request = self
            .http
            .request(method.clone(), format!("{}{path}", self.base))
            .bearer_auth(&self.key);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request
            .send()
            .await
            .map_err(|e| format!("{method} {path}: {e}"))?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format!("{method} {path}: {status} {text}"));
        }
        Ok(if text.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).unwrap_or(Value::String(text))
        })
    }
}

fn step(report: &mut Value, name: &str, started: Instant, detail: Value) {
    let ms = started.elapsed().as_millis() as u64;
    eprintln!("[self-test] {name}: {ms} ms {detail}");
    report["steps"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "step": name, "ms": ms, "detail": detail }));
}

/// The terminal: type a command and wait for its answer, as a person at the shell would.
async fn shell(token: &Value) -> Result<String, String> {
    let url = token["url"]
        .as_str()
        .ok_or("token has no url")?
        .trim_end_matches('/');
    let url = format!("{}/_hermitbox/terminal", url.replacen("http", "ws", 1));
    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|e| e.to_string())?;
    let protocols = format!(
        "hermitbox, hermitbox-token.{}",
        token["token"].as_str().unwrap_or_default()
    );
    request.headers_mut().insert(
        "Sec-WebSocket-Protocol",
        protocols
            .parse()
            .map_err(|_| "token is not a header value")?,
    );
    let (mut socket, _) = tokio_tungstenite::connect_async(request)
        .await
        .map_err(|e| format!("terminal {url}: {e}"))?;
    socket
        .send(Message::text(
            json!({"type": "resize", "cols": 100, "rows": 30}).to_string(),
        ))
        .await
        .map_err(|e| e.to_string())?;
    let typed = STANDARD.encode("echo hermitbox-$((6*7))\n");
    socket
        .send(Message::text(
            json!({"type": "stdin", "bytes": typed}).to_string(),
        ))
        .await
        .map_err(|e| e.to_string())?;
    let mut seen = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    while let Ok(Some(frame)) = tokio::time::timeout_at(deadline, socket.next()).await {
        let Ok(Message::Text(text)) = frame else {
            continue;
        };
        let Ok(event) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if let Some(bytes) = event["bytes"]
            .as_str()
            .and_then(|b| STANDARD.decode(b).ok())
        {
            seen.push_str(&String::from_utf8_lossy(&bytes));
        }
        // The shell's answer, not the echo of the typed line, which holds "$((6*7))", not "42".
        if seen.contains("hermitbox-42") {
            let _ = socket.close(None).await;
            return Ok(seen
                .lines()
                .filter(|l| l.contains("hermitbox-42"))
                .collect::<Vec<_>>()
                .join(" | "));
        }
    }
    Err(format!("the terminal never answered; it printed: {seen:?}"))
}

pub async fn run(
    layer: Layer,
    data: PathBuf,
    out: PathBuf,
    agent: Option<Agent>,
) -> Result<(), String> {
    let mut report = json!({ "platform": std::env::consts::OS, "arch": std::env::consts::ARCH, "layer": layer.name(), "steps": [] });
    let write =
        |report: &Value| std::fs::write(&out, serde_json::to_string_pretty(report).unwrap());
    let all = Instant::now();
    let result = async {
        let t = Instant::now();
        let reporter = |p: Progress| eprintln!("[self-test] {}: {}", p.step, p.detail);
        let running = host::ensure(&layer, data.join("hermitbox-up.log"), &reporter).await.map_err(|e| e.to_string())?;
        step(&mut report, "hermitbox running", t, json!({ "installedNow": running.installed_now, "supervised": running.supervisor.is_some(), "url": running.connection.url }));
        let api = Api { http: reqwest::Client::builder().timeout(Duration::from_secs(120)).build().unwrap(), base: running.connection.url.trim_end_matches('/').into(), key: running.connection.key.clone() };

        let t = Instant::now();
        let doctor = host::doctor(&layer).await.map_err(|e| e.to_string())?;
        step(&mut report, "doctor", t, doctor.get("tiers").cloned().unwrap_or(doctor.clone()));

        let t = Instant::now();
        let name = format!("desktop-self-test-{}", std::process::id());
        let made = api.call(reqwest::Method::POST, "/v1/sandboxes", Some(json!({ "name": name }))).await?;
        let id = made["id"].as_str().ok_or_else(|| format!("create answered {made}"))?.to_owned();
        let mut sandbox = made;
        let wait = Instant::now();
        while sandbox["state"] != "running" && wait.elapsed() < Duration::from_secs(300) {
            if sandbox["state"] == "failed" {
                return Err(format!("the sandbox failed: {sandbox}"));
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
            sandbox = api.call(reqwest::Method::GET, &format!("/v1/sandboxes/{id}"), None).await?;
        }
        step(&mut report, "sandbox created", t, json!({ "id": id, "state": sandbox["state"], "isolation": sandbox["isolation"] }));

        let result = async {
            let t = Instant::now();
            let token = api.call(reqwest::Method::POST, &format!("/v1/sandboxes/{id}/token"), None).await?;
            let said = shell(&token).await?;
            step(&mut report, "shell", t, json!(said));
            report["launchToShellMs"] = json!(all.elapsed().as_millis() as u64);

            let t = Instant::now();
            let agent_base = token["url"].as_str().unwrap_or_default().trim_end_matches('/').to_owned();
            let bearer = format!("Bearer {}", token["token"].as_str().unwrap_or_default());
            let server = r#"mkdir -p /tmp/preview && cd /tmp/preview && printf 'hello from hermitbox' > index.html && exec python3 -m http.server 8080"#;
            let started = api.http.post(format!("{agent_base}/_hermitbox/processes")).header("authorization", &bearer)
                .header("idempotency-key", format!("desktop-self-test-{}", std::process::id()))
                .json(&json!({ "command": ["sh", "-c", server] })).send().await.map_err(|e| e.to_string())?;
            if !started.status().is_success() {
                return Err(format!("starting the preview server: {} {}", started.status(), started.text().await.unwrap_or_default()));
            }
            let exposed: Value = {
                let mut last = String::new();
                let mut got = None;
                for _ in 0..60 {
                    let r = api.http.post(format!("{agent_base}/_hermitbox/ports")).header("authorization", &bearer).json(&json!({ "port": 8080 })).send().await.map_err(|e| e.to_string())?;
                    if r.status().is_success() { got = Some(r.json().await.map_err(|e| e.to_string())?); break; }
                    last = format!("{} {}", r.status(), r.text().await.unwrap_or_default());
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                got.ok_or_else(|| format!("exposing port 8080: {last}"))?
            };
            let preview = exposed["url"].as_str().ok_or_else(|| format!("expose answered {exposed}"))?.to_owned();
            let mut body = String::new();
            for _ in 0..60 {
                if let Ok(r) = api.http.get(&preview).send().await
                    && r.status().is_success()
                {
                    body = r.text().await.unwrap_or_default();
                    if body.contains("hello from hermitbox") { break; }
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            if !body.contains("hello from hermitbox") {
                return Err(format!("the preview at {preview} never served the page; last body {body:?}"));
            }
            step(&mut report, "preview", t, json!({ "url": preview }));

            if let Some(agent) = agent {
                let t = Instant::now();
                let server = layer.mcp_server();
                agents::connect(agent, &server).await.map_err(|e| e.to_string())?;
                let state = agents::state(agent);
                if state != agents::State::Connected {
                    return Err(format!("{} reads {state:?} after connecting", agent.name()));
                }
                step(&mut report, "agent connected", t, json!({ "agent": agent.name(), "server": server }));
                if agent == Agent::ClaudeCode {
                    // Claude Code's own health check starts the server and speaks MCP to it: the
                    // proof that the agent reaches hermitbox, through Lima or WSL where there is one.
                    let t = Instant::now();
                    let claude = agents::which("claude").ok_or("claude is not on PATH")?;
                    let mut list = tokio::process::Command::new(claude);
                    list.args(["mcp", "list"]).stdin(std::process::Stdio::null());
                    crate::host::env::quiet(&mut list);
                    let out = tokio::time::timeout(Duration::from_secs(180), list.output())
                        .await
                        .map_err(|_| "claude mcp list took over 3 minutes")?
                        .map_err(|e| e.to_string())?;
                    let text = String::from_utf8_lossy(&out.stdout).into_owned();
                    let line = text.lines().find(|l| l.starts_with("hermitbox:")).unwrap_or_default().to_owned();
                    if !line.contains("Connected") {
                        return Err(format!("claude mcp list: {text}{}", String::from_utf8_lossy(&out.stderr)));
                    }
                    step(&mut report, "agent reaches hermitbox", t, json!(line));
                }
            }
            Ok::<(), String>(())
        }
        .await;
        let t = Instant::now();
        let deleted = api.call(reqwest::Method::DELETE, &format!("/v1/sandboxes/{id}"), None).await;
        result?;
        deleted?;
        step(&mut report, "sandbox deleted", t, Value::Null);
        if let Some(mut child) = running.supervisor {
            let _ = child.kill().await;
        }
        Ok::<(), String>(())
    }
    .await;
    report["ok"] = json!(result.is_ok());
    report["totalMs"] = json!(all.elapsed().as_millis() as u64);
    if let Err(e) = &result {
        report["error"] = json!(e);
    }
    let _ = write(&report);
    layer.shutdown().await;
    result
}
