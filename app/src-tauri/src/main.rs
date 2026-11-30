mod daemon;
mod platform;
mod terminal;

use capy_core::state::{state_dir, StateStore};
use serde::Serialize;
use tauri::{Manager, State};

#[derive(Serialize)]
struct AppInfo {
    version: &'static str,
    gpu_compositing: bool,
    home: Option<String>,
}

#[derive(Serialize)]
struct BenchConfig {
    enabled: bool,
    command: Option<String>,
    expect: Option<String>,
    latency_samples: u32,
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        gpu_compositing: platform::gpu_compositing_enabled(),
        home: std::env::var("HOME").ok(),
    }
}

#[tauri::command]
fn bench_config() -> BenchConfig {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    BenchConfig {
        enabled: var("CAPY_BENCH").is_some(),
        command: var("CAPY_BENCH_CMD"),
        expect: var("CAPY_BENCH_EXPECT"),
        latency_samples: var("CAPY_BENCH_LATENCY").and_then(|v| v.parse().ok()).unwrap_or(0),
    }
}

#[tauri::command]
fn bench_mark(label: String) {
    if std::env::var_os("CAPY_BENCH").is_some() {
        println!("mark {label}");
    }
}

#[tauri::command]
fn state_load(name: String, store: State<StateStore>) -> Result<Option<String>, String> {
    store.load(&name).map_err(|e| e.to_string())
}

#[tauri::command]
fn state_save(name: String, json: String, store: State<StateStore>) -> Result<(), String> {
    store.save(&name, &json).map_err(|e| e.to_string())
}

fn main() {
    platform::configure_webkit();
    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            app.manage(StateStore::new(state_dir()));
            app.manage(daemon::DaemonClient::new());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            bench_config,
            bench_mark,
            state_load,
            state_save,
            terminal::term_spawn,
            terminal::term_attach,
            terminal::term_detach,
            terminal::term_kill,
            terminal::term_input,
            terminal::term_resize,
            terminal::term_scroll,
            terminal::term_frame,
            terminal::term_select,
            terminal::term_selection_text,
            terminal::term_list,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run capy");
}
