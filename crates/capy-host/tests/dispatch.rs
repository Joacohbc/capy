//! The JSON dispatcher `capy-web` uses: arguments in `camelCase`, typed errors, binary replies.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use capy_core::backups::Backups;
use capy_core::config::ConfigStore;
use capy_host::{dispatch, HostState, HostWorkspaces, Reply};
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
        dir_watcher: None,
        open_files: None,
        backups: Backups::new(dir.join("backups")),
        config: ConfigStore::new(dir.join("config")),
        home: dir.clone(),
    };
    (st, Dir(dir))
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
