//! Hermitbox Desktop's core: the commands the window calls. It brings hermitbox up through this
//! platform's layer (`host`), carries the window's SDK requests to the local API with the key
//! added (`api`), connects agents (`agents`), and opens previews. Not for drawing anything: the
//! window (`ui/`) does that, in the design system.
pub mod agents;
pub mod api;
pub mod host;
pub mod pins;
pub mod selftest;

use host::{Connection, Layer, McpServer, Progress};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Mutex, RwLock};
use tauri::ipc::Channel;
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;

pub struct App {
    pub layer: Layer,
    pub data: PathBuf,
    connection: RwLock<Option<Connection>>,
    supervisor: Mutex<Option<tokio::process::Child>>,
    starting: tokio::sync::Mutex<()>,
    streams: api::Streams,
    http: reqwest::Client,
}

/// The app's own data, named by its identifier as Tauri names app data: Linux
/// `~/.local/share/dev.hermitbox.desktop`, macOS `~/Library/Application Support/dev.hermitbox.desktop`,
/// Windows `%LOCALAPPDATA%\dev.hermitbox.desktop` (apart from the install folder, so an uninstall
/// never takes the Linux layer's disk with it by surprise).
pub fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("dev.hermitbox.desktop")
}

impl App {
    pub fn new(data: PathBuf) -> Self {
        Self {
            layer: Layer::for_this_machine(data.clone()),
            data,
            connection: RwLock::new(None),
            supervisor: Mutex::new(None),
            starting: tokio::sync::Mutex::new(()),
            streams: api::Streams::default(),
            http: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("HTTP client"),
        }
    }

    fn connection(&self) -> Result<Connection, String> {
        self.connection
            .read()
            .unwrap()
            .clone()
            .ok_or_else(|| "hermitbox is not running yet".into())
    }
}

#[tauri::command]
fn host_info(app: State<'_, App>) -> Value {
    json!({
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "layer": app.layer.name(),
        "hermitbox": pins::PINS.hermitbox.version,
        "app": env!("CARGO_PKG_VERSION"),
    })
}

/// Brings hermitbox up (installing it the first time) and returns the API's URL; the key stays here.
#[tauri::command]
async fn host_start(app: State<'_, App>, on_progress: Channel<Progress>) -> Result<Value, String> {
    let _once = app.starting.lock().await;
    if let Ok(c) = app.connection()
        && host::healthy(&c).await
    {
        return Ok(json!({ "url": c.url }));
    }
    std::fs::create_dir_all(&app.data).map_err(|e| e.to_string())?;
    let report = |p: Progress| {
        let _ = on_progress.send(p);
    };
    let running = host::ensure(&app.layer, app.data.join("hermitbox-up.log"), &report)
        .await
        .map_err(|e| e.to_string())?;
    let url = running.connection.url.clone();
    *app.connection.write().unwrap() = Some(running.connection);
    if let Some(child) = running.supervisor {
        *app.supervisor.lock().unwrap() = Some(child);
    }
    Ok(json!({ "url": url, "installedNow": running.installed_now }))
}

#[tauri::command]
async fn host_doctor(app: State<'_, App>) -> Result<Value, String> {
    host::doctor(&app.layer).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn api_fetch(
    app: State<'_, App>,
    request: api::ApiRequest,
    on_event: Channel<api::ApiEvent>,
) -> Result<(), String> {
    let c = app.connection()?;
    api::send(
        app.http.clone(),
        c.url,
        c.key,
        request,
        on_event,
        &app.streams,
    )
    .await;
    Ok(())
}

#[tauri::command]
fn api_abort(app: State<'_, App>, id: u64) {
    app.streams.abort(id);
}

#[tauri::command]
fn mcp_server(app: State<'_, App>) -> McpServer {
    app.layer.mcp_server()
}

#[tauri::command]
async fn agents_list() -> Vec<agents::Row> {
    tokio::task::spawn_blocking(agents::list)
        .await
        .unwrap_or_default()
}

#[tauri::command]
async fn agent_connect(
    handle: tauri::AppHandle,
    app: State<'_, App>,
    id: String,
) -> Result<agents::Outcome, String> {
    let agent = agents::Agent::parse(&id).ok_or("unknown agent")?;
    let outcome = agents::connect(agent, &app.layer.mcp_server())
        .await
        .map_err(|e| e.to_string())?;
    if let Some(link) = &outcome.open {
        handle
            .opener()
            .open_url(link, None::<&str>)
            .map_err(|e| e.to_string())?;
    }
    Ok(outcome)
}

#[tauri::command]
async fn agent_disconnect(id: String) -> Result<agents::State, String> {
    let agent = agents::Agent::parse(&id).ok_or("unknown agent")?;
    agents::disconnect(agent).await.map_err(|e| e.to_string())
}

/// Opens a sandbox's preview in a window of its own. Only this machine's hermitbox's URLs open.
#[tauri::command]
async fn open_preview(
    handle: tauri::AppHandle,
    app: State<'_, App>,
    url: String,
    title: String,
) -> Result<(), String> {
    let base = url::Url::parse(&app.connection()?.url).map_err(|e| e.to_string())?;
    let target = url::Url::parse(&url).map_err(|e| e.to_string())?;
    if target.origin() != base.origin() {
        return Err(format!("{url} is not this machine's hermitbox"));
    }
    let label = format!("preview-{}", handle.webview_windows().len());
    WebviewWindowBuilder::new(&handle, label, WebviewUrl::External(target))
        .title(title)
        .inner_size(1100.0, 760.0)
        .build()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(App::new(data_dir()))
        .invoke_handler(tauri::generate_handler![
            host_info,
            host_start,
            host_doctor,
            api_fetch,
            api_abort,
            mcp_server,
            agents_list,
            agent_connect,
            agent_disconnect,
            open_preview
        ])
        .build(tauri::generate_context!())
        .expect("Hermitbox Desktop starts")
        .run(|handle, event| {
            if let tauri::RunEvent::Exit = event {
                let app = handle.state::<App>();
                let child = app.supervisor.lock().unwrap().take();
                tauri::async_runtime::block_on(async {
                    if let Some(mut child) = child {
                        let _ = child.kill().await;
                    }
                    app.layer.shutdown().await;
                });
            }
        });
}
