//! Every `invoke("…")` in the UI must name a command some transport serves: a shared one
//! (`REGISTRY`) or a desktop-only one (`DESKTOP_ONLY`). A new command
//! that is not declared fails here instead of failing at runtime in one of the transports.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use capy_host::registry::{DESKTOP_ONLY, REGISTRY};

fn ui_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            ui_sources(&path, out);
        } else if matches!(path.extension().and_then(|e| e.to_str()), Some("js" | "svelte")) && !path.to_string_lossy().ends_with(".test.js") {
            out.push(path);
        }
    }
}

/// Names in `invoke("name"` / `invoke('name'`, with any whitespace after the parenthesis.
fn invoked(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("invoke(") {
        rest = &rest[at + "invoke(".len()..];
        let trimmed = rest.trim_start();
        let Some(quote) = trimmed.chars().next().filter(|c| *c == '"' || *c == '\'') else { continue };
        let name: String = trimmed[1..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if trimmed[1 + name.len()..].starts_with(quote) && !name.is_empty() {
            names.push(name);
        }
    }
    names
}

fn ui_commands() -> BTreeSet<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/src");
    let mut files = Vec::new();
    ui_sources(&root, &mut files);
    files.iter().flat_map(|f| invoked(&fs::read_to_string(f).unwrap())).collect()
}

#[test]
fn every_ui_command_is_declared() {
    let declared: BTreeSet<&str> = REGISTRY.iter().map(|c| c.name).chain(DESKTOP_ONLY.iter().copied()).collect();
    let missing: Vec<_> = ui_commands().into_iter().filter(|n| !declared.contains(n.as_str())).collect();
    assert!(missing.is_empty(), "invoked by the UI but declared nowhere (add to host_commands! or DESKTOP_ONLY): {missing:?}");
}

#[test]
fn each_command_is_declared_once() {
    let mut seen = BTreeSet::new();
    let dupes: Vec<_> = REGISTRY.iter().map(|c| c.name).chain(DESKTOP_ONLY.iter().copied()).filter(|n| !seen.insert(*n)).collect();
    assert!(dupes.is_empty(), "declared in more than one list: {dupes:?}");
}

/// Names registered in the desktop's `generate_handler![…]` (`module::name` or `name`).
fn desktop_handlers() -> BTreeSet<String> {
    let main = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/src-tauri/src/main.rs")).unwrap();
    let start = main.find("generate_handler![").expect("desktop handler list") + "generate_handler![".len();
    let end = start + main[start..].find(']').unwrap();
    main[start..end].split(',').map(|e| e.trim().rsplit("::").next().unwrap_or("").to_owned()).filter(|n| !n.is_empty()).collect()
}

#[test]
fn the_desktop_serves_exactly_the_commands_not_shared() {
    let desktop = desktop_handlers();
    let shadowed: Vec<_> = REGISTRY.iter().map(|c| c.name).filter(|n| desktop.contains(*n)).collect();
    assert!(shadowed.is_empty(), "shared commands still registered in main.rs (never reached): {shadowed:?}");
    let unserved: Vec<_> = DESKTOP_ONLY.iter().filter(|n| !desktop.contains(**n)).collect();
    assert!(unserved.is_empty(), "declared desktop-only but not registered in main.rs: {unserved:?}");
}

#[test]
fn browser_panels_are_shared_and_windows_stay_desktop_only() {
    for name in [
        "browser_list", "browser_open", "browser_hide", "browser_hide_all", "browser_close", "browser_resize", "browser_input",
        "browser_frame", "browser_navigate", "browser_reload", "browser_go", "browser_copy", "browser_files", "browser_dialog",
    ] {
        assert!(REGISTRY.iter().any(|c| c.name == name), "{name} must be shared with capy-web");
        assert!(!DESKTOP_ONLY.contains(&name), "{name} must not be desktop-only");
    }
    for name in ["browser_sign_in", "browser_agent_allow"] {
        assert!(DESKTOP_ONLY.contains(&name), "{name} stays desktop-only");
        assert!(!REGISTRY.iter().any(|c| c.name == name), "{name} must not be shared");
    }
}

#[test]
fn commands_whose_calls_must_not_overtake_each_other_are_ordered() {
    for name in ["fs_watch", "file_watch", "backup_write", "backup_delete", "config_set_key", "state_load", "state_save", "term_input", "term_resize", "term_scroll", "term_select", "term_detach", "term_kill", "search_start", "search_cancel", "git_watch", "agents_listen", "agents_set", "plugin_watch", "plugin_unwatch", "browser_input", "browser_navigate", "browser_reload", "browser_go", "browser_resize", "browser_dialog", "browser_open", "browser_close"] {
        assert!(REGISTRY.iter().any(|c| c.name == name && c.ordered), "{name} must be `ordered`");
    }
    let waiting: Vec<&str> = REGISTRY.iter().filter(|c| c.waits).map(|c| c.name).collect();
    assert_eq!(waiting, ["browser_open", "browser_close", "browser_go"], "the rest runs in place: on the desktop, in the main thread");
}

#[test]
fn the_scanner_finds_invocations() {
    assert_eq!(invoked(r#"await invoke("fs_list", { path }); invoke( 'file_read' ); invoke(name)"#), ["fs_list", "file_read"]);
    assert!(ui_commands().contains("fs_list"));
}
