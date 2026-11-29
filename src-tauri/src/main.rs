// Prevents an extra console window on Windows in release; the self-test writes its report to a file.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(at) = args.iter().position(|a| a == "--self-test") {
        let out = args
            .get(at + 1)
            .cloned()
            .unwrap_or_else(|| "self-test.json".into());
        let agent = args
            .iter()
            .position(|a| a == "--agent")
            .and_then(|i| args.get(i + 1))
            .map(|id| {
                hermitbox_desktop::agents::Agent::parse(id)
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
