//! Finds the AI agents on this machine and connects them to the local hermitbox through
//! `hermitbox mcp`, each in that agent's own simplest way: its own command where it has one
//! (`claude mcp add`, `codex mcp add`, `code --add-mcp`), its install link (Cursor), or, for Claude
//! Desktop, one entry in its config file written safely (no symlinks, a backup, an atomic rename).
//! No key is ever written: `hermitbox mcp` reads the saved credentials. Not for running agents.
use crate::host::McpServer;
use base64::Engine;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use tokio::process::Command;

pub const NAME: &str = "hermitbox";

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Agent {
    ClaudeCode,
    ClaudeDesktop,
    Cursor,
    VsCode,
    Codex,
    Chatgpt,
}

/// The design system's fixed order: Claude, Cursor, VS Code, Codex, ChatGPT.
pub const ALL: [Agent; 6] = [
    Agent::ClaudeCode,
    Agent::ClaudeDesktop,
    Agent::Cursor,
    Agent::VsCode,
    Agent::Codex,
    Agent::Chatgpt,
];

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Connected,
    Found,
    NotFound,
    /// ChatGPT on the web reaches only a public HTTPS MCP server, which this machine's isn't.
    NeedsRemote,
}

#[derive(Serialize, Clone, Debug)]
pub struct Row {
    pub agent: Agent,
    pub name: &'static str,
    pub state: State,
    pub how: &'static str,
}

impl Agent {
    pub fn parse(id: &str) -> Option<Agent> {
        ALL.into_iter().find(|a| {
            serde_json::to_value(a)
                .ok()
                .and_then(|v| v.as_str().map(|s| s == id))
                .unwrap_or(false)
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Agent::ClaudeCode => "Claude Code",
            Agent::ClaudeDesktop => "Claude Desktop",
            Agent::Cursor => "Cursor",
            Agent::VsCode => "VS Code",
            Agent::Codex => "Codex",
            Agent::Chatgpt => "ChatGPT",
        }
    }
}

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_default()
}

/// A program on the user's (login) PATH, with Windows' extensions.
pub fn which(program: &str) -> Option<PathBuf> {
    let path = crate::host::env::login_path()
        .map(str::to_owned)
        .or_else(|| std::env::var("PATH").ok())?;
    let separator = if cfg!(windows) { ';' } else { ':' };
    let extensions: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or(".EXE;.CMD;.BAT".into())
            .split(';')
            .map(|e| e.to_ascii_lowercase())
            .collect()
    } else {
        vec![String::new()]
    };
    path.split(separator)
        .filter(|d| !d.is_empty())
        .find_map(|dir| {
            extensions
                .iter()
                .map(|ext| Path::new(dir).join(format!("{program}{ext}")))
                .find(|p| p.is_file())
        })
}

fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_default()
}

fn claude_desktop_config() -> PathBuf {
    config_dir()
        .join("Claude")
        .join("claude_desktop_config.json")
}

fn vscode_user_mcp() -> PathBuf {
    config_dir().join("Code").join("User").join("mcp.json")
}

fn cursor_mcp() -> PathBuf {
    home().join(".cursor").join("mcp.json")
}

fn has_server(file: &Path, key: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else {
        return false;
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(v) => v.get(key).and_then(|s| s.get(NAME)).is_some(),
        // JSONC (VS Code allows comments): fall back to the entry's own quoted name.
        Err(_) => text.contains(&format!("\"{NAME}\"")),
    }
}

fn codex_connected() -> bool {
    std::fs::read_to_string(home().join(".codex").join("config.toml"))
        .map(|t| {
            t.lines()
                .any(|l| l.trim() == format!("[mcp_servers.{NAME}]"))
        })
        .unwrap_or(false)
}

fn app_present(names: &[&str]) -> bool {
    if cfg!(target_os = "macos") {
        names.iter().any(|n| {
            Path::new("/Applications").join(format!("{n}.app")).exists()
                || home()
                    .join("Applications")
                    .join(format!("{n}.app"))
                    .exists()
        })
    } else if cfg!(windows) {
        let local = dirs::data_local_dir().unwrap_or_default().join("Programs");
        names.iter().any(|n| local.join(n).exists())
    } else {
        false
    }
}

pub fn state(agent: Agent) -> State {
    let found = |yes: bool| if yes { State::Found } else { State::NotFound };
    match agent {
        Agent::ClaudeCode => {
            let user = std::fs::read_to_string(home().join(".claude.json"))
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .map(|v| v.get("mcpServers").and_then(|s| s.get(NAME)).is_some())
                .unwrap_or(false);
            if user {
                State::Connected
            } else {
                found(which("claude").is_some())
            }
        }
        Agent::ClaudeDesktop => {
            if has_server(&claude_desktop_config(), "mcpServers") {
                State::Connected
            } else {
                found(
                    claude_desktop_config().parent().is_some_and(Path::is_dir)
                        || app_present(&["Claude", "AnthropicClaude"]),
                )
            }
        }
        Agent::Cursor => {
            if has_server(&cursor_mcp(), "mcpServers") {
                State::Connected
            } else {
                found(
                    which("cursor").is_some()
                        || home().join(".cursor").is_dir()
                        || app_present(&["Cursor", "cursor"]),
                )
            }
        }
        Agent::VsCode => {
            if has_server(&vscode_user_mcp(), "servers") {
                State::Connected
            } else {
                found(
                    which("code").is_some()
                        || app_present(&["Visual Studio Code", "Microsoft VS Code"]),
                )
            }
        }
        Agent::Codex => {
            if codex_connected() {
                State::Connected
            } else {
                found(which("codex").is_some())
            }
        }
        Agent::Chatgpt => State::NeedsRemote,
    }
}

pub fn list() -> Vec<Row> {
    ALL.iter()
        .map(|&agent| Row {
            agent,
            name: agent.name(),
            state: state(agent),
            how: match agent {
                Agent::ClaudeCode => "claude mcp add",
                Agent::ClaudeDesktop => "claude_desktop_config.json",
                Agent::Cursor => "Cursor's install link",
                Agent::VsCode => "code --add-mcp",
                Agent::Codex => "codex mcp add",
                Agent::Chatgpt => "needs a public MCP endpoint",
            },
        })
        .collect()
}

/// The server entry, in the shape `mcpServers` files take.
pub fn entry(server: &McpServer) -> Value {
    let mut value = json!({ "command": server.command, "args": server.args });
    if !server.env.is_empty() {
        value["env"] = Value::Object(
            server
                .env
                .iter()
                .map(|(k, v)| (k.clone(), json!(v)))
                .collect(),
        );
    }
    value
}

/// Cursor's install link: the server JSON without its name, base64.
pub fn cursor_link(server: &McpServer) -> String {
    let config = base64::engine::general_purpose::STANDARD.encode(entry(server).to_string());
    let mut url =
        url::Url::parse("cursor://anysphere.cursor-deeplink/mcp/install").expect("static URL");
    url.query_pairs_mut()
        .append_pair("name", NAME)
        .append_pair("config", &config);
    url.into()
}

#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    #[error("{0} is not on this machine")]
    Missing(&'static str),
    #[error("{0}")]
    Refused(String),
    #[error("{what} failed: {output}")]
    Command { what: String, output: String },
    #[error("{0}: {1}")]
    Io(String, std::io::Error),
}

async fn run(program: &Path, args: &[String]) -> Result<String, ConnectError> {
    let mut command = Command::new(program);
    command.args(args).stdin(std::process::Stdio::null());
    crate::host::env::quiet(&mut command);
    let output = command
        .output()
        .await
        .map_err(|e| ConnectError::Io(program.display().to_string(), e))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if output.status.success() {
        Ok(text)
    } else {
        Err(ConnectError::Command {
            what: format!(
                "{} {}",
                program.display(),
                args.first().cloned().unwrap_or_default()
            ),
            output: text,
        })
    }
}

/// `<cli> mcp add hermitbox [--scope s] [--env K=V…] -- command args`, the form Claude Code and
/// Codex share. The name comes first: their `--env` takes several values, so a name after it would
/// be read as one more variable; `--` ends them.
fn mcp_add_args(server: &McpServer, scope: Option<&str>, env_flag: &str) -> Vec<String> {
    let mut args = vec!["mcp".into(), "add".into(), NAME.into()];
    if let Some(scope) = scope {
        args.extend(["--scope".into(), scope.into()]);
    }
    for (k, v) in &server.env {
        args.extend([env_flag.into(), format!("{k}={v}")]);
    }
    args.push("--".into());
    args.push(server.command.clone());
    args.extend(server.args.iter().cloned());
    args
}

/// Adds or replaces only the `hermitbox` entry under `key` in a JSON config file: never through a
/// symlink, keeping a `.bak`, writing a temporary file beside it and renaming it into place.
pub fn put_json_entry(file: &Path, key: &str, value: Option<Value>) -> Result<(), ConnectError> {
    let io = |what: &str| {
        let what = format!("{what} {}", file.display());
        move |e| ConnectError::Io(what, e)
    };
    if let Ok(meta) = std::fs::symlink_metadata(file)
        && meta.file_type().is_symlink()
    {
        return Err(ConnectError::Refused(format!(
            "{} is a symlink; Hermitbox writes only a regular file",
            file.display()
        )));
    }
    let existing = match std::fs::read_to_string(file) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(io("reading")(e)),
    };
    let mut root: Value = match &existing {
        Some(text) if !text.trim().is_empty() => serde_json::from_str(text).map_err(|e| {
            ConnectError::Refused(format!(
                "{} is not plain JSON ({e}); add the hermitbox entry by hand",
                file.display()
            ))
        })?,
        _ => Value::Object(Map::new()),
    };
    let object = root
        .as_object_mut()
        .ok_or_else(|| ConnectError::Refused(format!("{} is not a JSON object", file.display())))?;
    let servers = object
        .entry(key)
        .or_insert_with(|| Value::Object(Map::new()));
    let servers = servers.as_object_mut().ok_or_else(|| {
        ConnectError::Refused(format!("{key} in {} is not an object", file.display()))
    })?;
    match value {
        Some(v) => {
            servers.insert(NAME.into(), v);
        }
        None => {
            servers.remove(NAME);
        }
    }
    if let Some(parent) = file.parent() {
        crate::make_dirs(parent, 0o755).map_err(io("making the directory of"))?;
    }
    if let Some(text) = &existing {
        std::fs::write(file.with_extension("json.bak"), text).map_err(io("backing up"))?;
    }
    let temporary = file.with_extension("json.hermitbox-tmp");
    std::fs::write(
        &temporary,
        format!("{}\n", serde_json::to_string_pretty(&root).expect("JSON")),
    )
    .map_err(io("writing"))?;
    #[cfg(unix)]
    if let Ok(meta) = std::fs::metadata(file) {
        std::fs::set_permissions(&temporary, meta.permissions())
            .map_err(io("keeping the mode of"))?;
    }
    std::fs::rename(&temporary, file).map_err(io("replacing"))
}

/// What connecting did, for the window.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub state: State,
    /// A link the window opens for the agent to finish (Cursor's install flow).
    pub open: Option<String>,
    pub restart: bool,
}

pub async fn connect(agent: Agent, server: &McpServer) -> Result<Outcome, ConnectError> {
    let done = |restart| Outcome {
        state: state(agent),
        open: None,
        restart,
    };
    match agent {
        Agent::ClaudeCode => {
            let claude = which("claude").ok_or(ConnectError::Missing("claude"))?;
            let _ = run(&claude, &["mcp".into(), "remove".into(), "--scope".into(), "user".into(), NAME.into()]).await;
            run(&claude, &mcp_add_args(server, Some("user"), "--env")).await?;
            Ok(done(false))
        }
        Agent::Codex => {
            let codex = which("codex").ok_or(ConnectError::Missing("codex"))?;
            let _ = run(&codex, &["mcp".into(), "remove".into(), NAME.into()]).await;
            run(&codex, &mcp_add_args(server, None, "--env")).await?;
            Ok(done(false))
        }
        Agent::VsCode => {
            let code = which("code").ok_or(ConnectError::Missing("code"))?;
            let mut config = entry(server);
            config["name"] = json!(NAME);
            config["type"] = json!("stdio");
            run(&code, &["--add-mcp".into(), config.to_string()]).await?;
            Ok(done(false))
        }
        Agent::Cursor => Ok(Outcome { state: state(agent), open: Some(cursor_link(server)), restart: false }),
        Agent::ClaudeDesktop => {
            put_json_entry(&claude_desktop_config(), "mcpServers", Some(entry(server)))?;
            Ok(done(true))
        }
        Agent::Chatgpt => Err(ConnectError::Refused(
            "ChatGPT reaches only a public HTTPS MCP server; this machine's hermitbox is on loopback".into(),
        )),
    }
}

/// Removes exactly the entry `connect` made.
pub async fn disconnect(agent: Agent) -> Result<State, ConnectError> {
    match agent {
        Agent::ClaudeCode => {
            let claude = which("claude").ok_or(ConnectError::Missing("claude"))?;
            run(
                &claude,
                &[
                    "mcp".into(),
                    "remove".into(),
                    "--scope".into(),
                    "user".into(),
                    NAME.into(),
                ],
            )
            .await?;
        }
        Agent::Codex => {
            let codex = which("codex").ok_or(ConnectError::Missing("codex"))?;
            run(&codex, &["mcp".into(), "remove".into(), NAME.into()]).await?;
        }
        Agent::VsCode => put_json_entry(&vscode_user_mcp(), "servers", None)?,
        Agent::Cursor => put_json_entry(&cursor_mcp(), "mcpServers", None)?,
        Agent::ClaudeDesktop => put_json_entry(&claude_desktop_config(), "mcpServers", None)?,
        Agent::Chatgpt => {}
    }
    Ok(state(agent))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> McpServer {
        McpServer {
            command: "/x/limactl".into(),
            args: vec!["shell".into(), "hermitbox".into()],
            env: vec![("LIMA_HOME".into(), "/l".into())],
        }
    }

    #[test]
    fn the_add_command_passes_the_server_after_a_double_dash_with_no_key() {
        let args = mcp_add_args(&server(), Some("user"), "--env");
        assert_eq!(
            args,
            [
                "mcp",
                "add",
                "hermitbox",
                "--scope",
                "user",
                "--env",
                "LIMA_HOME=/l",
                "--",
                "/x/limactl",
                "shell",
                "hermitbox"
            ]
        );
        assert!(!args.iter().any(|a| a.contains("KEY")));
    }

    #[test]
    fn the_cursor_link_carries_the_entry_without_its_name() {
        let link = cursor_link(&server());
        let url = url::Url::parse(&link).unwrap();
        let config = url
            .query_pairs()
            .find(|(k, _)| k == "config")
            .unwrap()
            .1
            .into_owned();
        let value: Value = serde_json::from_slice(
            &base64::engine::general_purpose::STANDARD
                .decode(config)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(value["command"], "/x/limactl");
        assert!(value.get("name").is_none());
    }

    #[test]
    fn a_config_file_keeps_its_other_entries_and_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("claude_desktop_config.json");
        std::fs::write(
            &file,
            r#"{"mcpServers":{"other":{"command":"o"}},"theme":"dark"}"#,
        )
        .unwrap();
        put_json_entry(&file, "mcpServers", Some(entry(&server()))).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(v["mcpServers"]["other"]["command"], "o");
        assert_eq!(v["mcpServers"]["hermitbox"]["env"]["LIMA_HOME"], "/l");
        assert_eq!(v["theme"], "dark");
        assert!(file.with_extension("json.bak").exists());
        put_json_entry(&file, "mcpServers", None).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert!(
            v["mcpServers"].get("hermitbox").is_none() && v["mcpServers"].get("other").is_some()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_config_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("real.json");
        std::fs::write(&target, "{}").unwrap();
        let link = dir.path().join("config.json");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(matches!(
            put_json_entry(&link, "mcpServers", Some(json!({}))),
            Err(ConnectError::Refused(_))
        ));
    }

    #[test]
    fn plain_json_that_is_not_json_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mcp.json");
        std::fs::write(&file, "{ // comment\n }").unwrap();
        assert!(put_json_entry(&file, "servers", None).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ // comment\n }");
    }

    #[test]
    fn ids_round_trip() {
        for a in ALL {
            let id = serde_json::to_value(a).unwrap();
            assert_eq!(Agent::parse(id.as_str().unwrap()), Some(a));
        }
    }
}
