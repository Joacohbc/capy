mod platform;

use serde::Serialize;

#[derive(Serialize)]
struct AppInfo {
    version: &'static str,
    gpu_compositing: bool,
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo { version: env!("CARGO_PKG_VERSION"), gpu_compositing: platform::gpu_compositing_enabled() }
}

#[tauri::command]
fn bench_mark(label: String) {
    if std::env::var_os("CAPY_BENCH").is_some() {
        println!("mark {label}");
    }
}

fn main() {
    platform::configure_webkit();
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![app_info, bench_mark])
        .run(tauri::generate_context!())
        .expect("failed to run capy");
}
