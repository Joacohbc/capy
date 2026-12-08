mod app_icon;
mod askpass;
mod daemon;
mod editor;
mod files;
mod focus;
mod git;
mod notes;
mod plugins;
mod platform;
mod remote;
mod search;
mod spaces;
mod terminal;
mod update;
mod web;
mod workspace;

use capy_core::config::{config_dir, ConfigStore};
use capy_core::state::{state_dir, StateStore};
use serde::Serialize;
use tauri::{Emitter, Manager, State};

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

#[tauri::command]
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
fn state_load(name: String, store: State<StateStore>) -> Result<Option<String>, String> {
    store.load(&name).map_err(|e| e.to_string())
}

#[tauri::command]
fn state_save(name: String, json: String, store: State<StateStore>) -> Result<(), String> {
    store.save(&name, &json).map_err(|e| e.to_string())
}

#[tauri::command]
fn config_read(name: String, store: State<ConfigStore>) -> Result<Option<String>, String> {
    store.read(&name)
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

#[tauri::command]
fn config_dir_path(store: State<ConfigStore>) -> String {
    store.dir().to_string_lossy().into_owned()
}

/// Keeps the file watcher alive for the whole app lifetime.
struct ConfigWatcher(#[allow(dead_code)] Option<notify::RecommendedWatcher>);

const USAGE: &str = "usage: capy [--focus] | capy pet <command>

  (no flags)        open a new capy window
  --focus, --resume raise the capy window that is already open; open one if there is none
  pet <command>     talk to the pets of the open window (capy pet --help)
  --version         print the version
  --help            show this help";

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
        .register_uri_scheme_protocol("capy-plugin", |ctx, request| {
            use tauri::Manager;
            plugins::serve(&ctx.app_handle().state::<plugins::Plugins>(), &request)
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                use tauri::Manager;
                plugins::forget_window(&window.state::<plugins::Polls>(), window.label());
            }
        })
        .setup(|app| {
            app.manage(std::sync::Arc::new(focus::PetReplies::default()));
            focus::listen(app.handle().clone());
            app.manage(StateStore::new(state_dir()));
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
            app.manage(dir_watcher);
            let file_handle = app.handle().clone();
            let open_files = capy_core::fs::DirWatcher::new(move |_, path| {
                let _ = file_handle.emit("file-changed", path.to_string_lossy());
            })
            .map_err(|e| eprintln!("capy: open-file watch disabled: {e}"))
            .ok();
            app.manage(editor::OpenFileWatcher(open_files));
            app.manage(capy_core::backups::Backups::new(state_dir().join("backups")));
            app.manage(search::Searches::default());
            let git_handle = app.handle().clone();
            let repo_watcher = capy_core::fs::DirWatcher::with_limit(capy_core::git::MAX_WATCHED_DIRS, move |_, path| {
                if capy_core::git::is_relevant_change(path) {
                    let _ = git_handle.emit("git-changed", ());
                }
            })
            .map_err(|e| eprintln!("capy: git watch disabled: {e}"))
            .ok();
            app.manage(git::RepoWatcher { watcher: repo_watcher, roots: std::sync::Mutex::new(Vec::new()) });
            app.manage(config);
            let askpass_server = askpass::AskpassServer::start(app.handle().clone());
            app.manage(askpass_server.clone());
            let remotes = remote::RemotePool::new(askpass_server, app.handle().clone());
            let workspaces = workspace::Workspaces::new(remotes.clone());
            app.manage(plugins::Polls::new(&workspaces, remotes.clone(), app.handle().clone()));
            app.manage(workspaces);
            app.manage(remotes);
            app.manage(daemon::DaemonPool::new());
            app.manage(plugins::Plugins::new(state_dir().join("plugins"), config_dir().join("plugins")));
            let _ = app_icon::apply_initial(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            focus::pet_control_reply,
            app_info,
            bench_config,
            bench_mark,
            state_load,
            state_save,
            spaces::space_state_list,
            spaces::space_state_load,
            spaces::space_state_save,
            spaces::space_state_delete,
            app_icon::app_icon_apply,
            update::update_check,
            update::update_install,
            update::app_restart,
            config_read,
            config_dir_path,
            font_list,
            plugins::plugins_list,
            plugins::plugin_watch,
            plugins::plugin_unwatch,
            plugins::plugin_exec,
            plugins::sys_snapshot,
            plugins::sys_ports,
            terminal::term_cwd,
            files::fs_list,
            files::fs_create,
            files::fs_rename,
            files::fs_trash,
            files::fs_watch,
            files::theme_load,
            files::theme_list,
            files::config_set_key,
            editor::file_read,
            editor::file_write,
            editor::file_version,
            editor::file_watch,
            editor::backup_write,
            editor::backup_read,
            editor::backup_delete,
            editor::backup_keys,
            editor::index_search,
            editor::index_invalidate,
            editor::file_bytes,
            editor::open_path,
            notes::note_create,
            notes::note_open,
            notes::note_draft,
            notes::note_stage_bytes,
            notes::note_stage_file,
            notes::note_save,
            notes::note_checkpoint,
            notes::note_history,
            notes::note_jump,
            notes::note_close,
            notes::note_gc,
            notes::note_export_prompt,
            search::search_start,
            search::search_cancel,
            git::git_status,
            git::git_discover,
            git::git_worktrees,
            git::git_watch,
            git::git_diff,
            git::git_hunk,
            git::git_files,
            git::git_commit,
            git::git_head_pushed,
            git::git_last_message,
            git::git_push,
            git::git_pull,
            git::git_commit_diff,
            git::git_stash_list,
            git::git_stash_push,
            git::git_stash_action,
            git::git_stash_clear,
            git::git_log,
            git::git_branches,
            git::git_refs,
            git::git_commit_files,
            git::git_compare_files,
            git::git_compare_diff,
            git::git_compare_diff_batch,
            git::gh_prs,
            git::gh_available_cmd,
            git::gh_pr_checkout,
            git::gh_pr_fetch,
            git::gh_pr_info,
            git::gh_render_markdown,
            git::open_url,
            git::open_in_vscode,
            web::web_browsers,
            web::web_launch,
            terminal::term_spawn,
            terminal::term_saved_session,
            terminal::term_clear_saved_session,
            terminal::term_clear_recovery,
            terminal::term_attach,
            terminal::term_detach,
            terminal::term_kill,
            terminal::term_input,
            terminal::term_paste_image,
            terminal::term_resize,
            terminal::term_scroll,
            terminal::term_frame,
            terminal::term_select,
            terminal::term_selection_text,
            terminal::term_list,
            terminal::agents_listen,
            terminal::agents_set,
            terminal::notify_desktop,
            remote::ssh_config_hosts,
            remote::ssh_connect,
            remote::ssh_disconnect,
            remote::ssh_reconnect,
            remote::ssh_askpass_reply,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run capy");
}
