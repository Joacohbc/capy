//! The JSON dispatcher `capy-web` uses: arguments in `camelCase`, typed errors, binary replies.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use capy_core::backups::Backups;
use capy_core::config::ConfigStore;
use capy_core::state::StateStore;
use capy_host::daemon::DaemonPool;
use capy_host::{Channel, HostState, HostWorkspaces, RepoWatcher, Reply, SharedWatcher};
use capy_rpc::local::LocalWorkspace;
use serde_json::{json, Value};

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn host(name: &str) -> (HostState, Dir) {
    let dir = std::env::temp_dir().join(format!("capy-host-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    let local = Arc::new(LocalWorkspace::with_spaces_dir(Duration::from_secs(5), dir.join("spaces")));
    let st = HostState {
        workspaces: Arc::new(HostWorkspaces::new(local, None)),
        daemons: DaemonPool::new(),
        repo_watcher: Arc::new(RepoWatcher::new(None)),
        searches: Default::default(),
        state: Arc::new(StateStore::new(dir.join("state"))),
        info: json!({ "version": "test" }),
        dir_watcher: Arc::new(SharedWatcher::new(None)),
        open_files: Arc::new(SharedWatcher::new(None)),
        client: "test".into(),
        backups: Arc::new(Backups::new(dir.join("backups"))),
        config: Arc::new(ConfigStore::new(dir.join("config"))),
        home: dir.clone(),
    };
    (st, Dir(dir))
}

/// Dispatch with stream arguments rejected, like a client that never opens one.
fn dispatch(st: &HostState, name: &str, args: Value) -> Result<Reply, Value> {
    capy_host::dispatch(st, name, args, &|_| Err("sin canal".into()))
}

fn s(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

#[test]
fn json_commands_take_camel_case_arguments() {
    let (st, d) = host("camel");
    let file = d.0.join("files/a.txt");
    std::fs::write(&file, "hola").unwrap();
    let renamed = dispatch(&st, "fs_rename", json!({ "path": s(&file), "newName": "b.txt" })).unwrap();
    assert_eq!(renamed, Reply::Json(json!(s(&d.0.join("files/b.txt")))));
    let Reply::Json(listing) = dispatch(&st, "fs_list", json!({ "path": s(&d.0.join("files")) })).unwrap() else { panic!() };
    assert_eq!(listing["entries"].as_array().unwrap().len(), 1);
}

#[test]
fn file_bytes_is_a_binary_reply() {
    let (st, d) = host("bytes");
    std::fs::write(d.0.join("files/p.bin"), [0u8, 255]).unwrap();
    assert_eq!(dispatch(&st, "file_bytes", json!({ "path": s(&d.0.join("files/p.bin")) })).unwrap(), Reply::Bytes(vec![0, 255]));
}

#[test]
fn errors_keep_their_shape() {
    let (st, d) = host("errors");
    let missing = dispatch(&st, "file_read", json!({ "path": s(&d.0.join("nope.txt")) })).unwrap_err();
    assert_eq!(missing, json!({ "kind": "not_found" }));
    let unknown = dispatch(&st, "rm_rf", Value::Null).unwrap_err();
    assert!(unknown.as_str().unwrap().contains("comando desconocido"));
    let bad = dispatch(&st, "fs_list", json!({})).unwrap_err();
    assert!(bad.as_str().unwrap().contains("argumentos inválidos"));
}

#[test]
fn a_remote_host_without_ssh_support_fails_clearly() {
    let (st, _d) = host("remote");
    let err = dispatch(&st, "fs_list", json!({ "path": "/", "host": "pi" })).unwrap_err();
    assert!(err.as_str().unwrap().contains("SSH"));
}

#[test]
fn backups_round_trip_and_commands_without_arguments_accept_null() {
    let (st, _d) = host("backups");
    dispatch(&st, "backup_write", json!({ "key": "p-1", "json": "{\"a\":1}" })).unwrap();
    assert_eq!(dispatch(&st, "backup_keys", Value::Null).unwrap(), Reply::Json(json!(["p-1"])));
}

#[test]
fn a_stream_argument_becomes_the_channel_the_command_pushes_to() {
    let (st, d) = host("stream");
    std::fs::write(d.0.join("files/a.txt"), "needle here\n").unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<Value>();
    let tx = std::sync::Mutex::new(tx);
    let open = move |v: &Value| {
        assert_eq!(v, &json!("chan-7"));
        let tx = tx.lock().unwrap().clone();
        Ok(Channel::new(move |event| tx.send(event).is_ok()))
    };
    let args = json!({ "id": 3, "root": s(&d.0.join("files")), "query": "needle", "options": {}, "events": "chan-7" });
    capy_host::dispatch(&st, "search_start", args, &open).unwrap();
    let mut kinds = Vec::new();
    while let Ok(event) = rx.recv_timeout(Duration::from_secs(5)) {
        assert_eq!(event["id"], 3);
        kinds.push(event["kind"].as_str().unwrap().to_owned());
        if kinds.last().map(String::as_str) == Some("done") {
            break;
        }
    }
    assert_eq!(kinds, ["file", "done"]);
}

#[test]
fn a_command_with_a_stream_fails_cleanly_without_one() {
    let (st, d) = host("nostream");
    let args = json!({ "id": 1, "root": s(&d.0), "query": "x", "options": {} });
    assert_eq!(dispatch(&st, "search_start", args), Err(json!("sin canal")));
}

#[test]
fn app_state_and_space_layouts_round_trip() {
    let (st, _d) = host("state");
    assert_eq!(dispatch(&st, "app_info", Value::Null).unwrap(), Reply::Json(json!({ "version": "test" })));
    dispatch(&st, "state_save", json!({ "name": "workspace", "json": "{}" })).unwrap();
    assert_eq!(dispatch(&st, "state_load", json!({ "name": "workspace" })).unwrap(), Reply::Json(json!("{}")));
    let Reply::Json(saved) = dispatch(&st, "space_state_save", json!({ "id": "s1", "baseRev": 0, "json": "{}" })).unwrap() else { panic!() };
    assert_eq!(saved, json!({ "saved": { "rev": 1 } }));
}
