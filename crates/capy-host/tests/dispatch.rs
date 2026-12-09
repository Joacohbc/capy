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

type Samples = Arc<std::sync::Mutex<Vec<(String, Value)>>>;

fn host(name: &str) -> (HostState, Dir) {
    let (st, dir, _) = host_with_samples(name);
    (st, dir)
}

fn host_with_samples(name: &str) -> (HostState, Dir, Samples) {
    let dir = std::env::temp_dir().join(format!("capy-host-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    let local = Arc::new(LocalWorkspace::with_spaces_dir(Duration::from_secs(5), dir.join("spaces")));
    let samples: Samples = Arc::default();
    let seen = samples.clone();
    let sink: capy_host::plugins::PollSink = Arc::new(move |client, payload| seen.lock().unwrap().push((client.to_owned(), payload)));
    let st = HostState {
        polls: Arc::new(capy_host::plugins::Polls::new(local.clone(), sink)),
        plugins: Arc::new(capy_host::plugins::Plugins::new(dir.join("builtin-plugins"), dir.join("config/plugins"))),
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
    (st, Dir(dir), samples)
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

#[test]
fn plugins_enforce_their_permissions_and_samples_reach_the_client_that_asked() {
    let (st, dir, samples) = host_with_samples("plugins");
    let demo = dir.0.join("config/plugins/demo");
    std::fs::create_dir_all(&demo).unwrap();
    std::fs::write(demo.join("plugin.json"), r#"{ "id": "demo", "permissions": ["system"] }"#).unwrap();

    let Ok(Reply::Json(list)) = dispatch(&st, "plugins_list", json!({})) else { panic!("plugins_list") };
    let ids: Vec<&str> = list.as_array().unwrap().iter().filter_map(|p| p["id"].as_str()).collect();
    assert!(ids.contains(&"demo") && ids.len() > 1, "user plugin next to the built-in ones: {ids:?}");

    let undeclared = dispatch(&st, "plugin_exec", json!({ "id": "demo", "argv": ["rm", "-rf", "/tmp/x"] }));
    assert!(undeclared.unwrap_err().to_string().contains("exec:rm"));
    let undeclared = dispatch(&st, "plugin_watch", json!({ "id": "demo", "key": "k", "spec": { "exec": ["ls"], "every": 1000 } }));
    assert!(undeclared.is_err(), "a watch may only run programs the plugin declared");

    dispatch(&st, "plugin_watch", json!({ "id": "demo", "key": "snap", "spec": { "system": "snapshot", "every": 1000 } })).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while samples.lock().unwrap().is_empty() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let (client, payload) = samples.lock().unwrap().first().cloned().expect("a first sample");
    assert_eq!(client, "test");
    assert_eq!(payload["key"], "demo/snap");
    assert!(payload["value"].is_object(), "{payload}");
    dispatch(&st, "plugin_unwatch", json!({ "id": "demo", "key": "snap" })).unwrap();
}

#[test]
fn a_handoff_package_describes_the_repository_and_lands_where_agents_read_prompts() {
    let (st, dir) = host("handoff");
    let repo = dir.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| assert!(std::process::Command::new("git").args(args).current_dir(&repo).status().unwrap().success());
    git(&["init", "-q", "-b", "trunk"]);
    git(&["config", "user.name", "t"]);
    git(&["config", "user.email", "t@t"]);
    git(&["config", "commit.gpgsign", "false"]);
    std::fs::write(repo.join("a.txt"), "1\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "init"]);
    std::fs::write(repo.join("a.txt"), "2\n").unwrap();

    let Ok(Reply::Json(summary)) = dispatch(&st, "handoff_summary", json!({ "cwd": s(&repo) })) else { panic!("handoff_summary") };
    assert_eq!((summary["branch"].as_str(), summary["dirtyTotal"].as_u64()), (Some("trunk"), Some(1)));
    assert!(summary["patch"].is_null(), "the summary never carries the patch");

    let args = json!({ "cwd": s(&repo), "agent": "claude", "conversationId": "abc-1", "patch": true, "note": "Terminar el parser" });
    let Ok(Reply::Json(exported)) = dispatch(&st, "handoff_export", args) else { panic!("handoff_export") };
    let md = std::fs::read_to_string(exported["mdPath"].as_str().unwrap()).unwrap();
    assert!(md.contains("`trunk`") && md.contains("Terminar el parser") && md.contains("+2") && md.contains("abc-1"));
    let _ = std::fs::remove_dir_all(exported["dir"].as_str().unwrap());

    let bad = dispatch(&st, "handoff_export", json!({ "cwd": s(&repo), "agent": "rm -rf", "patch": false, "note": "" }));
    assert!(bad.is_err(), "agent names end up in typed commands: only plain tokens");
}

#[test]
fn an_upload_lands_privately_under_its_sanitized_name() {
    let (st, _dir) = host("upload");
    let path = capy_host::upload::stage_upload(&st, None, "../Captura 1.png", b"\x89PNG\r\n\x1a\nxx".to_vec()).unwrap();
    assert!(path.starts_with("/tmp/capy-prompts/upload-") && path.ends_with("/assets/Captura_1.png"), "{path}");
    assert_eq!(std::fs::read(&path).unwrap(), b"\x89PNG\r\n\x1a\nxx");
    let _ = std::fs::remove_dir_all(std::path::Path::new(&path).parent().unwrap().parent().unwrap());
    assert!(capy_host::upload::stage_upload(&st, None, "a.png", Vec::new()).is_err());
    assert!(capy_host::upload::stage_upload(&st, None, "a.bin", vec![0; capy_core::paste::MAX_UPLOAD_BYTES + 1]).is_err());
}
