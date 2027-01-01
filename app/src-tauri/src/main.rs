mod app_icon;
mod askpass;
mod board;
mod browser;
mod control;
mod daemon;
mod files;
mod focus;
mod host;
mod git;
mod notes;
mod notices;
mod plugins;
mod platform;
mod remote;
mod terminal;
mod update;
mod web;
mod webserve;
mod secrets;
mod portexpose;
mod webtunnel;
mod workspace;

use capy_core::config::{config_dir, ConfigStore};
use capy_core::state::{state_dir, StateStore};
use serde::Serialize;
use tauri::{Emitter, Manager};

#[derive(Serialize)]
struct AppInfo {
    version: &'static str,
    gpu_compositing: bool,
    home: Option<String>,
    is_release: bool,
}

#[derive(Serialize)]
struct BenchConfig {
    enabled: bool,
    command: Option<String>,
    expect: Option<String>,
    latency_samples: u32,
    terminals: u32,
    open: Option<String>,
}

/// What `app_info` answers on the desktop (`capy_host::cmd::app_info`).
fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        gpu_compositing: platform::gpu_compositing_enabled(),
        home: std::env::var("HOME").ok(),
        is_release: app_icon::IS_RELEASE,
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
        open: var("CAPY_BENCH_OPEN"),
        terminals: var("CAPY_BENCH_TERMINALS").and_then(|v| v.parse().ok()).unwrap_or(1),
    }
}

#[tauri::command]
fn bench_mark(label: String) {
    if std::env::var_os("CAPY_BENCH").is_some() {
        println!("mark {label}");
    }
}

#[tauri::command]
fn font_list(monospace: bool) -> Result<Vec<String>, String> {
    // fontconfig is what WebKitGTK resolves font-family names against, so its family names are exact.
    let filter = if monospace { ":spacing=mono" } else { ":" };
    let out = std::process::Command::new("fc-list").args([filter, "family"]).output().map_err(|e| format!("fc-list: {e}"))?;
    let mut families: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.split(',').next())
        .map(|f| f.trim().replace('\\', ""))
        .filter(|f| !f.is_empty())
        .collect();
    families.sort_by_key(|f| f.to_lowercase());
    families.dedup();
    Ok(families)
}

/// Keeps the file watcher alive for the whole app lifetime.
struct ConfigWatcher(#[allow(dead_code)] Option<notify::RecommendedWatcher>);

#[cfg(not(any(windows, target_os = "android")))]
fn is_allowed_navigation_url(url: &tauri::Url) -> bool {
    url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.scheme() == "tauri"
        && url.host_str() == Some("localhost")
}

#[cfg(any(windows, target_os = "android"))]
fn is_allowed_navigation_url(url: &tauri::Url) -> bool {
    url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(url.scheme(), "http" | "https")
        && url.host_str() == Some("tauri.localhost")
}

const USAGE: &str = "usage: capy [--focus] | capy ui <command> | capy mcp | capy pet <command>

  (no flags)        open a new capy window
  --focus, --resume raise the capy window that is already open; open one if there is none
  ui <command>      see and control the open window (capy ui --help)
  mcp               the same commands as an MCP server; capy mcp install <agent>
                    connects one
  pet <command>     talk to the pets of the open window (capy pet --help)
  --version         print the version
  --help            show this help

To use this machine from a browser, run capy-web (capy-web --help) or press the globe in the
tab bar.";

fn main() {
    if std::env::var_os("CAPY_ASKPASS").is_some() {
        std::process::exit(askpass::run_helper());
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("pet") {
        if matches!(args.get(1).map(String::as_str), Some("--help" | "-h") | None) {
            return println!("{}", capy_core::petctl::USAGE);
        }
        std::process::exit(focus::pet_cli(&args[1..]));
    }
    match args.first().map(String::as_str) {
        Some("ui") => std::process::exit(control::cli(&args[1..])),
        Some("mcp") => std::process::exit(control::mcp(&args[1..])),
        _ => {}
    }
    for arg in args {
        match arg.as_str() {
            "--askpass" => std::process::exit(askpass::run_helper()),
            "--focus" | "--resume" => {
                if focus::focus_running() {
                    return;
                }
            }
            "--version" | "-V" => return println!("capy {}", env!("CARGO_PKG_VERSION")),
            "--help" | "-h" => return println!("{USAGE}"),
            other => {
                eprintln!("capy: unknown option {other}\n\n{USAGE}");
                std::process::exit(2);
            }
        }
    }
    update::remember_exe();
    platform::configure_webkit();
    app_icon::configure_process_class();
    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("navigation-guard")
                .on_navigation(|_webview, url| is_allowed_navigation_url(url))
                .build(),
        )
        .register_uri_scheme_protocol("capy-plugin", |ctx, request| {
            use tauri::Manager;
            plugins::serve(&ctx.app_handle().state::<std::sync::Arc<capy_host::HostState>>().plugins, &request)
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                use tauri::Manager;
                let host = window.state::<std::sync::Arc<capy_host::HostState>>();
                host.polls.forget(&host.workspaces, window.label());
                window.state::<std::sync::Arc<capy_core::browser::Pool>>().shutdown();
            }
        })
        .setup(|app| {
            app.manage(std::sync::Arc::new(focus::Replies::<capy_core::petctl::PetReply>::default()));
            app.manage(std::sync::Arc::new(focus::Replies::<capy_core::control::Reply>::default()));
            focus::listen(app.handle().clone());
            app.manage(std::sync::Arc::new(capy_core::recovery::TerminalRecoveryStore::new(state_dir().join("terminals"))));
            let config = ConfigStore::new(config_dir());
            let handle = app.handle().clone();
            let watcher = config
                .watch(move |name| {
                    let _ = handle.emit("config-changed", name);
                })
                .map_err(|e| eprintln!("capy: config hot reload disabled: {e}"))
                .ok();
            app.manage(ConfigWatcher(watcher));
            let fs_handle = app.handle().clone();
            let dir_watcher = capy_core::fs::DirWatcher::new(move |dir, _| {
                let _ = fs_handle.emit("fs-changed", dir.to_string_lossy());
            })
            .map_err(|e| eprintln!("capy: explorer watch disabled: {e}"))
            .ok();
            let file_handle = app.handle().clone();
            let open_files = capy_core::fs::DirWatcher::new(move |_, path| {
                let _ = file_handle.emit("file-changed", path.to_string_lossy());
            })
            .map_err(|e| eprintln!("capy: open-file watch disabled: {e}"))
            .ok();
            let git_handle = app.handle().clone();
            let repo_watcher = capy_core::fs::DirWatcher::with_limit(capy_core::git::MAX_WATCHED_DIRS, move |_, path| {
                if capy_core::git::is_relevant_change(path) {
                    let _ = git_handle.emit("git-changed", ());
                }
            })
            .map_err(|e| eprintln!("capy: git watch disabled: {e}"))
            .ok();
            app.manage(config);
            let askpass_server = askpass::AskpassServer::start(app.handle().clone());
            app.manage(askpass_server.clone());
            let remotes = remote::RemotePool::new(askpass_server, app.handle().clone());
            let workspaces = workspace::Workspaces::new(remotes.clone());
            let daemons = capy_host::daemon::DaemonPool::new();
            let polls = std::sync::Arc::new(capy_host::plugins::Polls::new(workspaces.0.local.clone(), plugins::sink(app.handle().clone())));
            let notices = std::sync::Arc::new(capy_core::notices::Notices::new(&state_dir()));
            let web_devices = std::sync::Arc::new(capy_core::web_devices::Devices::new(&state_dir()));
            app.manage(notices::Bell::start(notices.clone(), web_devices.clone()));
            app.manage(std::sync::Arc::new(capy_host::HostState {
                workspaces: workspaces.0.clone(),
                daemons: daemons.clone(),
                repo_watcher: std::sync::Arc::new(capy_host::RepoWatcher::new(repo_watcher)),
                searches: Default::default(),
                state: std::sync::Arc::new(StateStore::new(state_dir())),
                info: serde_json::to_value(app_info()).unwrap_or_default(),
                dir_watcher: std::sync::Arc::new(capy_host::SharedWatcher::new(dir_watcher)),
                open_files: std::sync::Arc::new(capy_host::SharedWatcher::new(open_files)),
                client: "main".into(),
                plugins: std::sync::Arc::new(capy_host::plugins::Plugins::new(state_dir().join("plugins"), config_dir().join("plugins"))),
                polls,
                backups: std::sync::Arc::new(capy_core::backups::Backups::new(state_dir().join("backups"))),
                config: std::sync::Arc::new(ConfigStore::new(config_dir())),
                home: std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(|| "/".into()),
                notices: notices.clone(),
                web_devices: web_devices.clone(),
                web_device: None,
            }));
            app.manage(workspaces);
            app.manage(remotes);
            app.manage(webserve::WebServer::default());
            app.manage(webtunnel::WebTunnel::default());
            app.manage(portexpose::PortTunnels::default());
            std::thread::spawn(webtunnel::sweep_stale_configs);
            app.manage(daemons);
            app.manage(capy_core::browser::Pool::new(state_dir().join("browser")));
            let _ = app_icon::apply_initial(app.handle());
            Ok(())
        })
        .invoke_handler(host::invoke_handler(tauri::generate_handler![
            focus::pet_control_reply,
            board::board_close,
            board::board_file,
            board::board_open,
            board::board_ping,
            board::board_place,
            board::board_theme,
            control::question_answer,
            control::ui_control_reply,
            bench_config,
            bench_mark,
            app_icon::app_icon_apply,
            update::update_check,
            update::update_install,
            update::app_restart,
            font_list,
            files::open_path,
            notes::note_create,
            notes::note_discard_cached,
            notes::note_discard_staged,
            notes::note_inspect,
            notes::note_open,
            notes::note_archive_bytes,
            notes::note_asset_bytes,
            notes::note_media_bytes,
            notes::note_draft,
            notes::note_draft_asset_read,
            notes::note_draft_asset_save,
            notes::note_draft_read,
            notes::note_clear_staging_draft,
            notes::note_stage_bytes,
            notes::note_stage_file,
            notes::note_save,
            notes::note_checkpoint,
            notes::note_history,
            notes::note_jump,
            notes::note_close,
            notes::note_gc,
            notes::note_export_prompt,
            git::open_url,
            git::open_in_vscode,
            browser::browser_agent_allow,
            browser::browser_list,
            browser::browser_open,
            browser::browser_hide,
            browser::browser_hide_all,
            browser::browser_close,
            browser::browser_resize,
            browser::browser_input,
            browser::browser_frame,
            browser::browser_navigate,
            browser::browser_reload,
            browser::browser_go,
            browser::browser_copy,
            browser::browser_files,
            browser::browser_dialog,
            browser::browser_sign_in,
            web::web_browsers,
            web::web_launch,
            webserve::web_serve_start,
            webserve::web_serve_stop,
            webserve::web_serve_open,
            webserve::web_serve_code,
            webserve::web_serve_status,
            webtunnel::web_access_detect,
            webtunnel::web_tunnel_start,
            webtunnel::web_tunnel_stop,
            webtunnel::web_tunnel_status,
            portexpose::port_expose_list,
            portexpose::port_expose_start,
            portexpose::port_expose_stop,
            webtunnel::web_cloudflare_setup,
            webtunnel::web_cloudflare_config_get,
            webtunnel::web_cloudflare_config_set,
            terminal::term_paste_image,
            notices::notice_add,
            terminal::notify_desktop,
            remote::ssh_config_hosts,
            remote::ssh_connect,
            remote::ssh_disconnect,
            remote::ssh_reconnect,
            remote::ssh_askpass_reply,
        ]))
        .run(tauri::generate_context!())
        .expect("failed to run capy");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_guard_allows_only_the_app_origin() {
        #[cfg(not(any(windows, target_os = "android")))]
        for allowed in ["tauri://localhost/"] {
            let url: tauri::Url = allowed.parse().unwrap();
            assert!(is_allowed_navigation_url(&url), "{allowed}");
        }
        #[cfg(any(windows, target_os = "android"))]
        for allowed in ["http://tauri.localhost/index.html", "https://tauri.localhost/"] {
            let url: tauri::Url = allowed.parse().unwrap();
            assert!(is_allowed_navigation_url(&url), "{allowed}");
        }
        for blocked in [
            "https://example.com/",
            "http://example.com/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "http://127.0.0.1:1420/",
            "http://localhost:1420/",
            "file://tauri.localhost/etc/passwd",
            "http://tauri.localhost:8080/",
            "ftp://tauri.localhost/",
            "tauri://other/",
            "tauri://localhost:1234/",
            "http://user@tauri.localhost/",
            "http://user:pass@tauri.localhost/",
        ] {
            let url: tauri::Url = blocked.parse().unwrap();
            assert!(!is_allowed_navigation_url(&url), "{blocked}");
        }
        #[cfg(not(any(windows, target_os = "android")))]
        {
            let blocked: tauri::Url = "http://tauri.localhost/".parse().unwrap();
            assert!(!is_allowed_navigation_url(&blocked));
        }
    }
}
