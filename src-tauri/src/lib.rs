//! Hermitbox Desktop's core: the commands the window calls. It brings hermitbox up through this
//! platform's layer (`host`), carries the window's SDK requests to the local API with the key
//! added (`api`), connects agents (`agents`), and opens previews. Not for drawing anything: the
//! window (`ui/`) does that, in the design system.
pub mod agents;
pub mod api;
pub mod host;
pub mod pins;
pub mod selftest;
pub mod uninstall;
pub mod updater;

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
    updating: tokio::sync::Mutex<()>,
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

/// Makes `path` and any missing parents. New parents are 0755 and `path` itself `leaf` on Unix,
/// whatever the session's umask: a desktop session's 002 would leave a new `~/.local` group-writable,
/// and hermitbox's installer refuses a managed path that others can write.
pub fn make_dirs(path: &std::path::Path, leaf: u32) -> std::io::Result<()> {
    if path.is_dir() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o755)
            .create(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(leaf))
    }
    #[cfg(not(unix))]
    {
        let _ = leaf;
        std::fs::create_dir_all(path)
    }
}

impl App {
    pub fn new(data: PathBuf) -> Self {
        Self {
            layer: Layer::for_this_machine(data.clone()),
            data,
            connection: RwLock::new(None),
            supervisor: Mutex::new(None),
            starting: tokio::sync::Mutex::new(()),
            updating: tokio::sync::Mutex::new(()),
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

#[cfg(all(test, unix))]
mod tests {
    #[test]
    fn new_parents_are_not_group_writable_under_a_loose_umask() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        // SAFETY: tests in this module set no other process state.
        let old = unsafe { libc_umask(0o002) };
        let leaf = dir.path().join(".local/share/app");
        super::make_dirs(&leaf, 0o700).unwrap();
        unsafe { libc_umask(old) };
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir.path().join(".local")), 0o755);
        assert_eq!(mode(&leaf), 0o700);
    }

    unsafe extern "C" {
        #[link_name = "umask"]
        fn libc_umask(mask: u32) -> u32;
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
        "uninstall": uninstall::command_line(),
        "update_channel": updater::read_channel(&app.data),
    })
}

/// Brings hermitbox up (installing it the first time) and returns the API's URL; the key stays here.
///
/// A failure comes back as `HostError::for_window`: plain words for the person, what the window
/// offers next, and the tool's own words kept for the details and the log.
#[tauri::command]
async fn host_start(app: State<'_, App>, on_progress: Channel<Progress>) -> Result<Value, Value> {
    let _once = app.starting.lock().await;
    if let Ok(c) = app.connection()
        && host::healthy(&c).await
    {
        return Ok(json!({ "url": c.url }));
    }
    let log = app.data.join("hermitbox-up.log");
    make_dirs(&app.data, 0o700).map_err(|e| {
        host::HostError::Io {
            what: "making the app's data folder".into(),
            source: e,
        }
        .for_window()
    })?;
    let report = |p: Progress| {
        let _ = on_progress.send(p);
    };
    let running = match host::ensure(&app.layer, log.clone(), &report).await {
        Ok(running) => running,
        Err(e) => {
            note(&log, &e);
            return Err(e.for_window());
        }
    };
    let url = running.connection.url.clone();
    *app.connection.write().unwrap() = Some(running.connection);
    if let Some(child) = running.supervisor {
        *app.supervisor.lock().unwrap() = Some(child);
    }
    Ok(json!({ "url": url, "installedNow": running.installed_now }))
}

/// Keeps a failure's full text beside the install log, where a person or a bug report finds it.
fn note(log: &std::path::Path, error: &host::HostError) {
    use std::io::Write as _;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
    {
        let _ = writeln!(f, "hermitbox desktop: {error}");
        if let host::HostError::Blocked(b) = error
            && let Some(said) = &b.said
        {
            let _ = writeln!(f, "{said}");
        }
    }
}

/// Restarts Windows when setup asked for it; the app opens again afterwards (`host::wsl`'s RunOnce).
#[tauri::command]
async fn host_restart() -> Result<(), String> {
    if !cfg!(target_os = "windows") {
        return Err("Only Windows setup asks for a restart.".into());
    }
    let mut command = tokio::process::Command::new("shutdown.exe");
    command.args([
        "/r",
        "/t",
        "15",
        "/c",
        "Restarting to finish turning on WSL2 for Hermitbox. Hermitbox opens again afterwards.",
    ]);
    host::env::quiet(&mut command);
    let status = command.status().await.map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "Windows refused the restart ({status}); restart from the Start menu."
        ))
    }
}

/// Removes Hermitbox Desktop and everything it put on this machine (`uninstall`); the window
/// shows the outcome and then quits, and the app's own files go after that.
#[tauri::command]
async fn uninstall(
    app: State<'_, App>,
    on_progress: Channel<Progress>,
) -> Result<uninstall::Outcome, String> {
    let _once = app.starting.lock().await;
    let child = app.supervisor.lock().unwrap().take();
    if let Some(mut child) = child {
        let _ = child.kill().await;
    }
    *app.connection.write().unwrap() = None;
    let report = |p: Progress| {
        let _ = on_progress.send(p);
    };
    Ok(uninstall::run(&app.layer, &app.data, &report).await)
}

#[tauri::command]
fn quit(handle: tauri::AppHandle) {
    handle.exit(0);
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

/// Checks dl.hbx.sh for a newer eligible version of Hermitbox Desktop on the active channel.
#[tauri::command]
async fn update_check(app: State<'_, App>) -> Result<updater::UpdateStatus, String> {
    let channel = updater::read_channel(&app.data);
    updater::check(&updater::Source::for_channel(channel))
        .await
        .map_err(|e| e.to_string())
}

/// Switches and persists the update channel (`stable` or `nightly`).
#[tauri::command]
async fn update_set_channel(
    app: State<'_, App>,
    channel: updater::UpdateChannel,
) -> Result<updater::UpdateChannel, String> {
    updater::write_channel(&app.data, channel).map_err(|e| e.to_string())?;
    Ok(channel)
}

/// Downloads the newer release for this platform on the active channel, checks its SHA-512 and
/// ML-DSA-65 statement against keys/desktop-release.pem, installs it, and exits so it restarts.
#[tauri::command]
async fn update_install(
    handle: tauri::AppHandle,
    app: State<'_, App>,
    on_progress: Channel<updater::UpdateProgress>,
) -> Result<updater::AppliedUpdate, String> {
    let _once = app.updating.lock().await;
    make_dirs(&app.data, 0o700).map_err(|e| e.to_string())?;
    let report = |p: updater::UpdateProgress| {
        let _ = on_progress.send(p);
    };
    let channel = updater::read_channel(&app.data);
    let applied = updater::apply(
        &updater::Source::for_channel(channel),
        &app.data,
        &[],
        report,
    )
    .await
    .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        handle.exit(0);
    });
    Ok(applied)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(App::new(data_dir()))
        .invoke_handler(tauri::generate_handler![
            host_info,
            host_start,
            host_restart,
            uninstall,
            quit,
            host_doctor,
            api_fetch,
            api_abort,
            mcp_server,
            agents_list,
            agent_connect,
            agent_disconnect,
            open_preview,
            update_check,
            update_set_channel,
            update_install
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
