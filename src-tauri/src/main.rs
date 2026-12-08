//! Entrypoint for `hermitbox-desktop`: launches the Tauri window, removes the app and everything it
//! put on the machine with `--uninstall`, or runs `--self-test` /
//! `--self-test-update` in CI to prove the packaged binary end to end on each platform. Not for
//! application logic: that lives in the library crate (`lib.rs`).
// Prevents an extra console window on Windows in release; self-tests write reports to files.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::json;
use std::path::PathBuf;

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn write_started_marker(path: &str) -> Result<(), String> {
    let payload = json!({
        "pid": std::process::id(),
        "version": env!("CARGO_PKG_VERSION"),
        "exe": std::env::current_exe().ok().map(|p| p.display().to_string()),
        "appimage": std::env::var("APPIMAGE").ok(),
    });
    std::fs::write(path, serde_json::to_string_pretty(&payload).unwrap()).map_err(|e| e.to_string())
}

fn run_update_selftest(args: &[String]) -> i32 {
    let report_path = flag_value(args, "--report").unwrap_or_else(|| "update-test.json".into());
    let feed = flag_value(args, "--feed").unwrap_or_default();
    let key_path = flag_value(args, "--key").unwrap_or_default();
    let relaunch_marker = flag_value(args, "--relaunch-marker");

    let steps = std::sync::Mutex::new(Vec::<serde_json::Value>::new());
    let result = (|| -> Result<hermitbox_desktop::updater::AppliedUpdate, String> {
        let parsed =
            hermitbox_desktop::updater::verify::check_feed_url(&feed).map_err(|e| e.to_string())?;
        if !hermitbox_desktop::updater::verify::is_loopback(&parsed) {
            return Err(format!(
                "refusing non-loopback --feed URL in --self-test-update: {feed}"
            ));
        }
        let pem = std::fs::read_to_string(&key_path)
            .map_err(|e| format!("reading public key {key_path}: {e}"))?;
        let source = hermitbox_desktop::updater::Source {
            feed_url: feed,
            public_key_pem: pem,
            current_version: env!("CARGO_PKG_VERSION").into(),
            channel: hermitbox_desktop::updater::UpdateChannel::default_for_version(env!(
                "CARGO_PKG_VERSION"
            )),
        };
        let data = hermitbox_desktop::data_dir();
        hermitbox_desktop::make_dirs(&data, 0o700).map_err(|e| e.to_string())?;
        let relaunch_args: Vec<String> = match relaunch_marker {
            Some(marker) => vec!["--write-started".into(), marker],
            None => Vec::new(),
        };
        let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
        runtime
            .block_on(hermitbox_desktop::updater::apply(
                &source,
                &data,
                &relaunch_args,
                |p| {
                    eprintln!("[update-test] {}: {}", p.step, p.detail);
                    steps
                        .lock()
                        .unwrap()
                        .push(json!({ "step": p.step, "detail": p.detail }));
                },
            ))
            .map_err(|e| e.to_string())
    })();

    let report = match &result {
        Ok(applied) => json!({
            "ok": true,
            "pid": std::process::id(),
            "version": applied.version,
            "target": applied.target,
            "sha512": applied.sha512,
            "bytes": applied.bytes,
            "steps": *steps.lock().unwrap(),
        }),
        Err(err) => json!({
            "ok": false,
            "pid": std::process::id(),
            "error": err,
            "steps": *steps.lock().unwrap(),
        }),
    };
    let _ = std::fs::write(
        PathBuf::from(&report_path),
        serde_json::to_string_pretty(&report).unwrap(),
    );
    if result.is_ok() { 0 } else { 1 }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(path) = flag_value(&args, "--write-started") {
        std::process::exit(if write_started_marker(&path).is_ok() {
            0
        } else {
            1
        });
    }
    if args.iter().any(|a| a == "--uninstall") {
        std::process::exit(hermitbox_desktop::uninstall::command(
            hermitbox_desktop::data_dir(),
        ));
    }
    if args.iter().any(|a| a == "--self-test-update") {
        std::process::exit(run_update_selftest(&args));
    }
    if let Some(at) = args.iter().position(|a| a == "--self-test") {
        let out = args
            .get(at + 1)
            .cloned()
            .unwrap_or_else(|| "self-test.json".into());
        let agent = flag_value(&args, "--agent").map(|id| {
            hermitbox_desktop::agents::Agent::parse(&id)
                .unwrap_or_else(|| panic!("unknown agent {id}"))
        });
        let data = hermitbox_desktop::data_dir();
        hermitbox_desktop::make_dirs(&data, 0o700).expect("the app's data directory");
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let layer = hermitbox_desktop::host::Layer::for_this_machine(data.clone());
        let result = runtime.block_on(hermitbox_desktop::selftest::run(
            layer,
            data,
            out.into(),
            agent,
        ));
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    hermitbox_desktop::run();
}
