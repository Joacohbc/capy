//! Stateless workspace RPC server run by `capyd --workspace-stdio`.

use std::collections::HashMap;
use std::io::{BufReader, BufWriter, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use capy_core::files;
use capy_core::fs::{self, DirWatcher};
use capy_core::git::{self, CommitMode, Hunk, HunkAction, StashAction, StashMode};
use capy_core::index::FileIndex;
use capy_core::search;
use capy_core::state::write_atomic;
use capy_core::sysinfo::Sampler;

use crate::{read_msg, write_msg, RpcRequest, RpcResponse, MAX_BINARY_BYTES, MAX_NOTE_ARCHIVE_BYTES, WORKSPACE_RPC_VERSION};

const PR_STATES: [&str; 4] = ["open", "closed", "merged", "all"];
const PR_FIELDS: &str = "number,title,author,state,isDraft,headRefName,updatedAt,url";
const EXEC_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_EXEC_OUTPUT: usize = 4 * 1024 * 1024;
const PROMPT_ROOT: &str = "/tmp/capy-prompts";
const MAX_PROMPT_EXPORTS: usize = 20;
const PROMPT_MAX_AGE_SECS: u64 = 24 * 60 * 60;

struct WorkerCtx {
    tx: Sender<RpcResponse>,
    dir_watcher: Option<DirWatcher>,
    file_watcher: Option<DirWatcher>,
    git_watcher: Option<DirWatcher>,
    git_root: Option<PathBuf>,
    index: Arc<FileIndex>,
    searches: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>>,
    sampler: Arc<Mutex<Sampler>>,
}

/// Runs the framed RPC loop over `reader` and `writer` until EOF or fatal I/O error.
pub fn serve_stdio<R: Read, W: Write + Send + 'static>(reader: R, writer: W) {
    let (tx, rx) = mpsc::channel::<RpcResponse>();
    let writer_thread = std::thread::spawn(move || {
        let mut out = BufWriter::new(writer);
        for msg in rx {
            if write_msg(&mut out, &msg).is_err() {
                break;
            }
        }
    });

    let mut input = BufReader::new(reader);
    if !handshake(&mut input, &tx) {
        drop(tx);
        let _ = writer_thread.join();
        return;
    }

    let fs_tx = tx.clone();
    let dir_watcher = DirWatcher::new(move |dir, _| {
        let _ = fs_tx.send(RpcResponse::FsChanged { dir: dir.to_string_lossy().into_owned() });
    })
    .ok();

    let file_tx = tx.clone();
    let file_watcher = DirWatcher::new(move |_, path| {
        let _ = file_tx.send(RpcResponse::FileChanged { path: path.to_string_lossy().into_owned() });
    })
    .ok();

    let git_tx = tx.clone();
    let git_watcher = DirWatcher::with_limit(git::MAX_WATCHED_DIRS, move |_, path| {
        if git::is_relevant_change(path) {
            let _ = git_tx.send(RpcResponse::GitChanged);
        }
    })
    .ok();

    let mut ctx = WorkerCtx {
        tx: tx.clone(),
        dir_watcher,
        file_watcher,
        git_watcher,
        git_root: None,
        index: Arc::new(FileIndex::default()),
        searches: Arc::new(Mutex::new(HashMap::new())),
        sampler: Arc::new(Mutex::new(Sampler::default())),
    };

    while let Ok(req) = read_msg::<_, RpcRequest>(&mut input) {
        handle(req, &mut ctx);
    }

    cancel_all(&ctx.searches);
    drop(ctx);
    drop(tx);
    let _ = writer_thread.join();
}

fn handshake<R: Read>(input: &mut R, tx: &Sender<RpcResponse>) -> bool {
    match read_msg::<_, RpcRequest>(input) {
        Ok(RpcRequest::Hello { version }) if version == WORKSPACE_RPC_VERSION => {
            tx.send(RpcResponse::Welcome { version: WORKSPACE_RPC_VERSION }).is_ok()
        }
        Ok(RpcRequest::Hello { version }) => {
            let _ = tx.send(RpcResponse::Error {
                req: None,
                message: format!("workspace rpc mismatch: server {WORKSPACE_RPC_VERSION}, client {version}"),
            });
            false
        }
        _ => false,
    }
}

fn cancel_all(searches: &Mutex<HashMap<u64, Arc<AtomicBool>>>) {
    let mut running = searches.lock().unwrap_or_else(|e| e.into_inner());
    for flag in running.values() {
        flag.store(true, Ordering::Relaxed);
    }
    running.clear();
}

fn send_json<T: serde::Serialize>(tx: &Sender<RpcResponse>, req: u64, res: Result<T, String>) {
    match res.and_then(|v| serde_json::to_string(&v).map_err(|e| e.to_string())) {
        Ok(json) => {
            let _ = tx.send(RpcResponse::Json { req, json });
        }
        Err(message) => {
            let _ = tx.send(RpcResponse::Error { req: Some(req), message });
        }
    }
}

fn send_unit(tx: &Sender<RpcResponse>, req: u64, res: Result<(), String>) {
    match res {
        Ok(()) => {
            let _ = tx.send(RpcResponse::Unit { req });
        }
        Err(message) => {
            let _ = tx.send(RpcResponse::Error { req: Some(req), message });
        }
    }
}

fn send_text(tx: &Sender<RpcResponse>, req: u64, res: Result<String, String>) {
    match res {
        Ok(text) => {
            let _ = tx.send(RpcResponse::Text { req, text });
        }
        Err(message) => {
            let _ = tx.send(RpcResponse::Error { req: Some(req), message });
        }
    }
}

fn handle(msg: RpcRequest, ctx: &mut WorkerCtx) {
    let tx = &ctx.tx;
    match msg {
        RpcRequest::Hello { .. } => {}
        RpcRequest::FsList { req, path } => match fs::list_dir(Path::new(&path)) {
            Ok(listing) => {
                let _ = tx.send(RpcResponse::FsListing { req, listing });
            }
            Err(e) => {
                let _ = tx.send(RpcResponse::Error { req: Some(req), message: e.to_string() });
            }
        },
        RpcRequest::FsCreate { req, parent, relative, dir } => match fs::create(Path::new(&parent), &relative, dir) {
            Ok(path) => {
                let _ = tx.send(RpcResponse::Path { req, path: path.to_string_lossy().into_owned() });
            }
            Err(message) => {
                let _ = tx.send(RpcResponse::Error { req: Some(req), message });
            }
        },
        RpcRequest::FsRename { req, path, new_name } => match fs::rename(Path::new(&path), &new_name) {
            Ok(path) => {
                let _ = tx.send(RpcResponse::Path { req, path: path.to_string_lossy().into_owned() });
            }
            Err(message) => {
                let _ = tx.send(RpcResponse::Error { req: Some(req), message });
            }
        },
        RpcRequest::FsTrash { req, path } => send_unit(tx, req, fs::trash(Path::new(&path))),
        RpcRequest::FsWatch { dirs } => {
            if let Some(w) = &ctx.dir_watcher {
                w.set(&dirs.into_iter().map(PathBuf::from).collect::<Vec<_>>());
            }
        }
        RpcRequest::FileRead { req, path } => match files::read_text(Path::new(&path)) {
            Ok(file) => {
                let _ = tx.send(RpcResponse::FileReadOk { req, file });
            }
            Err(err) => {
                let _ = tx.send(RpcResponse::FileReadErr { req, error: err.into() });
            }
        },
        RpcRequest::FileWrite { req, path, text, expected, force } => {
            match files::write_text(Path::new(&path), &text, expected, force) {
                Ok(outcome) => {
                    let _ = tx.send(RpcResponse::FileWrite { req, outcome: outcome.into() });
                }
                Err(e) => {
                    let _ = tx.send(RpcResponse::Error { req: Some(req), message: e.to_string() });
                }
            }
        }
        RpcRequest::FileVersion { req, path } => {
            let version = files::current_version(Path::new(&path));
            let _ = tx.send(RpcResponse::FileVersion { req, version });
        }
        RpcRequest::FileWatch { paths } => {
            if let Some(w) = &ctx.file_watcher {
                let mut dirs: Vec<PathBuf> =
                    paths.iter().filter_map(|p| Path::new(p).parent().map(Path::to_path_buf)).collect();
                dirs.sort();
                dirs.dedup();
                w.set(&dirs);
            }
        }
        RpcRequest::FileBytes { req, path } => {
            let res = (|| -> Result<Vec<u8>, String> {
                let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
                if size > MAX_BINARY_BYTES {
                    return Err(format!("archivo demasiado grande ({} MB)", size / 1024 / 1024));
                }
                std::fs::read(&path).map_err(|e| e.to_string())
            })();
            match res {
                Ok(bytes) => {
                    let _ = tx.send(RpcResponse::FileBytes { req, bytes });
                }
                Err(message) => {
                    let _ = tx.send(RpcResponse::Error { req: Some(req), message });
                }
            }
        }
        RpcRequest::WriteBytesAtomic { req, path, bytes } => {
            let res = (|| -> Result<(), String> {
                if bytes.len() > MAX_NOTE_ARCHIVE_BYTES {
                    return Err("archivo demasiado grande".into());
                }
                let p = Path::new(&path);
                if let Some(parent) = p.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                write_atomic(p, &bytes).map_err(|e| e.to_string())
            })();
            send_unit(tx, req, res);
        }
        RpcRequest::IndexSearch { req, root, query } => {
            let idx = ctx.index.clone();
            let tx = tx.clone();
            std::thread::spawn(move || {
                let results = idx.search(Path::new(&root), &query);
                let _ = tx.send(RpcResponse::IndexResults { req, results });
            });
        }
        RpcRequest::IndexInvalidate => ctx.index.invalidate(),
        RpcRequest::SearchStart { id, root, query, options } => {
            let cancel = Arc::new(AtomicBool::new(false));
            {
                let mut running = ctx.searches.lock().unwrap_or_else(|e| e.into_inner());
                for flag in running.values() {
                    flag.store(true, Ordering::Relaxed);
                }
                running.clear();
                running.insert(id, cancel.clone());
            }
            let tx = tx.clone();
            std::thread::spawn(move || {
                let result = search::search(&PathBuf::from(root), &query, &options, &cancel, |file| {
                    let _ = tx.send(RpcResponse::SearchFile { id, file });
                });
                let _ = match result {
                    Ok(summary) => tx.send(RpcResponse::SearchDone { id, summary }),
                    Err(message) => tx.send(RpcResponse::SearchError { id, message }),
                };
            });
        }
        RpcRequest::SearchCancel => cancel_all(&ctx.searches),

        // --- Git & GitHub CLI (Slice 3) ---
        RpcRequest::GitStatus { req, dir } => {
            let tx = tx.clone();
            std::thread::spawn(move || send_json(&tx, req, git::status(Path::new(&dir))));
        }
        RpcRequest::GitWatch { root } => {
            let next = root.map(PathBuf::from);
            if ctx.git_root != next {
                if let Some(w) = &ctx.git_watcher {
                    w.set(&next.as_deref().map(git::watch_dirs).unwrap_or_default());
                }
                ctx.git_root = next;
            }
        }
        RpcRequest::GitDiff { req, root, path, orig, staged } => {
            let tx = tx.clone();
            std::thread::spawn(move || send_json(&tx, req, git::diff(Path::new(&root), &path, orig.as_deref(), staged)));
        }
        RpcRequest::GitHunk { req, root, path, hunk_json, action_json } => {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let res = (|| -> Result<(), String> {
                    let hunk: Hunk = serde_json::from_str(&hunk_json).map_err(|e| e.to_string())?;
                    let action: HunkAction = serde_json::from_str(&action_json).map_err(|e| e.to_string())?;
                    git::apply_hunk(Path::new(&root), &path, hunk, action)
                })();
                send_unit(&tx, req, res);
            });
        }
        RpcRequest::GitFiles { req, root, paths, action } => {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let root = Path::new(&root);
                let res = match action.as_str() {
                    "stage" => git::stage(root, &paths),
                    "unstage" => git::unstage(root, &paths),
                    "discard" => git::discard(root, &paths),
                    "delete" => git::delete_untracked(root, &paths),
                    other => Err(format!("acción desconocida: {other}")),
                };
                send_unit(&tx, req, res);
            });
        }
        RpcRequest::GitCommit { req, root, message, mode_json } => {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let res = serde_json::from_str::<CommitMode>(&mode_json)
                    .map_err(|e| e.to_string())
                    .and_then(|mode| git::commit(Path::new(&root), &message, mode));
                send_text(&tx, req, res);
            });
        }
        RpcRequest::GitHeadPushed { req, root } => {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(RpcResponse::Bool { req, value: git::head_pushed(Path::new(&root)) });
            });
        }
        RpcRequest::GitLastMessage { req, root } => {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(RpcResponse::OptText { req, text: git::last_message(Path::new(&root)) });
            });
        }
        RpcRequest::GitPush { req, root } => {
            let tx = tx.clone();
            std::thread::spawn(move || send_text(&tx, req, git::push(Path::new(&root))));
        }
        RpcRequest::GitPull { req, root } => {
            let tx = tx.clone();
            std::thread::spawn(move || send_text(&tx, req, git::pull(Path::new(&root))));
        }
        RpcRequest::GitCommitDiff { req, root, commit, path, orig } => {
            let tx = tx.clone();
            std::thread::spawn(move || {
                send_json(&tx, req, git::commit_diff(Path::new(&root), &commit, &path, orig.as_deref()));
            });
        }
        RpcRequest::GitStashList { req, root } => {
            let tx = tx.clone();
            std::thread::spawn(move || send_json(&tx, req, git::stash_list(Path::new(&root))));
        }
        RpcRequest::GitStashPush { req, root, mode_json, message } => {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let res = serde_json::from_str::<StashMode>(&mode_json)
                    .map_err(|e| e.to_string())
                    .and_then(|mode| git::stash_push(Path::new(&root), mode, &message));
                send_unit(&tx, req, res);
            });
        }
        RpcRequest::GitStashAction { req, root, index, action_json } => {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let res = serde_json::from_str::<StashAction>(&action_json)
                    .map_err(|e| e.to_string())
                    .and_then(|action| git::stash_action(Path::new(&root), index, action));
                send_unit(&tx, req, res);
            });
        }
        RpcRequest::GitStashClear { req, root } => {
            let tx = tx.clone();
            std::thread::spawn(move || send_unit(&tx, req, git::stash_clear(Path::new(&root))));
        }
        RpcRequest::GitLog { req, root, branch, query, skip } => {
            let tx = tx.clone();
            std::thread::spawn(move || send_json(&tx, req, git::log(Path::new(&root), &branch, &query, skip)));
        }
        RpcRequest::GitBranches { req, root } => {
            let tx = tx.clone();
            std::thread::spawn(move || match git::branches(Path::new(&root)) {
                Ok(items) => {
                    let _ = tx.send(RpcResponse::Strings { req, items });
                }
                Err(message) => {
                    let _ = tx.send(RpcResponse::Error { req: Some(req), message });
                }
            });
        }
        RpcRequest::GitCommitFiles { req, root, commit } => {
            let tx = tx.clone();
            std::thread::spawn(move || send_json(&tx, req, git::commit_files(Path::new(&root), &commit)));
        }
        RpcRequest::GhAvailable { req } => {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(RpcResponse::Bool { req, value: gh_available() });
            });
        }
        RpcRequest::GhPrs { req, root, state, query } => {
            let tx = tx.clone();
            std::thread::spawn(move || match run_gh_prs(&root, &state, &query) {
                Ok(text) => {
                    let _ = tx.send(RpcResponse::OptText { req, text });
                }
                Err(message) => {
                    let _ = tx.send(RpcResponse::Error { req: Some(req), message });
                }
            });
        }
        RpcRequest::GhPrCheckout { req, root, number } => {
            let tx = tx.clone();
            std::thread::spawn(move || send_unit(&tx, req, run_gh_checkout(&root, number)));
        }

        // --- Remote note prompt export (Slice 3) ---
        RpcRequest::ExportPrompt { req, slug, markdown, assets } => {
            let tx = tx.clone();
            std::thread::spawn(move || send_json(&tx, req, export_prompt_remote(&slug, &markdown, &assets)));
        }

        // --- Sidebar plugins: system, ports, exec (Slice 4) ---
        RpcRequest::SysSnapshot { req } => {
            let sampler = ctx.sampler.clone();
            let tx = tx.clone();
            std::thread::spawn(move || {
                let snap = sampler.lock().unwrap_or_else(|e| e.into_inner()).sample();
                send_json(&tx, req, Ok(snap));
            });
        }
        RpcRequest::SysPorts { req } => {
            let sampler = ctx.sampler.clone();
            let tx = tx.clone();
            std::thread::spawn(move || {
                let ports = sampler.lock().unwrap_or_else(|e| e.into_inner()).ports();
                send_json(&tx, req, Ok(ports));
            });
        }
        RpcRequest::Exec { req, argv, cwd } => {
            let tx = tx.clone();
            std::thread::spawn(move || send_json(&tx, req, run_exec(&argv, cwd.as_deref())));
        }
    }
}

fn gh_available() -> bool {
    Command::new("gh").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

fn run_gh_prs(root: &str, state: &str, query: &str) -> Result<Option<String>, String> {
    if !gh_available() {
        return Ok(None);
    }
    let state = if PR_STATES.contains(&state) { state } else { "open" };
    let mut c = Command::new("gh");
    c.current_dir(root).env("GH_PROMPT_DISABLED", "1").stdin(Stdio::null());
    c.args(["pr", "list", "--limit", "50", "--json", PR_FIELDS, "--state", state]);
    if !query.trim().is_empty() {
        c.arg("--search").arg(query.trim());
    }
    let out = c.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(Some(String::from_utf8_lossy(&out.stdout).into_owned()))
}

fn run_gh_checkout(root: &str, number: u32) -> Result<(), String> {
    let out = Command::new("gh")
        .current_dir(root)
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .args(["pr", "checkout", &number.to_string()])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct RemoteExported {
    dir: String,
    md_path: String,
    markdown: String,
}

fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains('/') && !name.contains('\\') && !name.contains('\0')
}

fn prune_prompts(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    let now = std::time::SystemTime::now();
    let mut dirs: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    dirs.retain(|(at, path)| {
        let old = now.duration_since(*at).map(|d| d.as_secs() > PROMPT_MAX_AGE_SECS).unwrap_or(false);
        if old {
            let _ = std::fs::remove_dir_all(path);
        }
        !old
    });
    dirs.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in dirs.iter().skip(MAX_PROMPT_EXPORTS - 1) {
        let _ = std::fs::remove_dir_all(path);
    }
}

fn export_prompt_remote(slug: &str, markdown: &str, assets: &[(String, Vec<u8>)]) -> Result<RemoteExported, String> {
    let slug: String = slug.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(48).collect();
    let root = Path::new(PROMPT_ROOT);
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let _ = std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o700));
    prune_prompts(root);
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let dir = root.join(format!("{}-{secs}", if slug.is_empty() { "note" } else { &slug }));
    let out_assets = dir.join("assets");
    std::fs::create_dir_all(&out_assets).map_err(|e| e.to_string())?;
    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    for (name, bytes) in assets {
        if is_plain_name(name) {
            let _ = std::fs::write(out_assets.join(name), bytes);
        }
    }
    let markdown = markdown.replace("{{ASSETS}}/", &format!("{}/", out_assets.display()));
    let md_path = dir.join("prompt.md");
    std::fs::write(&md_path, &markdown).map_err(|e| e.to_string())?;
    Ok(RemoteExported { dir: dir.to_string_lossy().into_owned(), md_path: md_path.to_string_lossy().into_owned(), markdown })
}

#[derive(serde::Serialize)]
struct RemoteExecResult {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn resolve_program(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return Some(PathBuf::from(name));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    dirs.extend([home.join(".local/bin"), home.join(".cargo/bin"), home.join(".bun/bin"), PathBuf::from("/usr/local/bin")]);
    dirs.into_iter().map(|d| d.join(name)).find(|p| p.is_file())
}

/// Plugin command that dies with the thread waiting on it. Without this, a worker that exits
/// (window closed, link dropped, reconnect) orphans every in-flight command to PID 1, and slow
/// ones such as `docker ps` pile up on the server poll after poll.
fn exec_command(program: &Path, args: &[String]) -> Command {
    use std::os::unix::process::CommandExt;
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    capy_core::env::scrub_agent_markers(&mut cmd);
    unsafe {
        cmd.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    cmd
}

fn run_exec(argv: &[String], cwd: Option<&str>) -> Result<RemoteExecResult, String> {
    let program = argv.first().ok_or("argv vacío")?;
    let resolved = resolve_program(program).ok_or_else(|| format!("no se encontró «{program}»"))?;
    let mut cmd = exec_command(&resolved, &argv[1..]);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let mut child = cmd.spawn().map_err(|e| format!("{program}: {e}"))?;
    let mut out = child.stdout.take().ok_or("sin stdout")?;
    let mut err = child.stderr.take().ok_or("sin stderr")?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut out).take(MAX_EXEC_OUTPUT as u64).read_to_end(&mut buf);
        buf
    });
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut err).take(64 * 1024).read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(status);
        }
        if start.elapsed() > EXEC_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let stdout = String::from_utf8_lossy(&reader.join().unwrap_or_default()).into_owned();
    let stderr = String::from_utf8_lossy(&err_reader.join().unwrap_or_default()).into_owned();
    match status {
        Some(s) => Ok(RemoteExecResult { code: s.code(), stdout, stderr }),
        None => Err(format!("{program} tardó más de {} s", EXEC_TIMEOUT.as_secs())),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn run_session(requests: &[RpcRequest]) -> Vec<RpcResponse> {
        let mut wire_in = Vec::new();
        for req in requests {
            write_msg(&mut wire_in, req).unwrap();
        }
        let out = Arc::new(Mutex::new(Vec::<u8>::new()));
        struct SharedBuf(Arc<Mutex<Vec<u8>>>);
        impl Write for SharedBuf {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        serve_stdio(Cursor::new(wire_in), SharedBuf(out.clone()));
        let bytes = out.lock().unwrap().clone();
        let mut cursor = Cursor::new(bytes);
        let mut responses = Vec::new();
        while let Ok(msg) = read_msg::<_, RpcResponse>(&mut cursor) {
            responses.push(msg);
        }
        responses
    }

    #[test]
    fn rpc_handles_fs_versioned_write_conflict_and_binary_bytes() {
        let dir = std::env::temp_dir().join(format!("capy-rpc-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("hello.txt");
        let bin = dir.join("pic.bin");
        std::fs::write(&file, "v1").unwrap();
        std::fs::write(&bin, [0u8, 1, 2, 255]).unwrap();

        let res1 = run_session(&[
            RpcRequest::Hello { version: WORKSPACE_RPC_VERSION },
            RpcRequest::FsList { req: 1, path: dir.to_string_lossy().into_owned() },
            RpcRequest::FileRead { req: 2, path: file.to_string_lossy().into_owned() },
            RpcRequest::FileBytes { req: 3, path: bin.to_string_lossy().into_owned() },
            RpcRequest::WriteBytesAtomic { req: 5, path: dir.join("atomic.bin").to_string_lossy().into_owned(), bytes: vec![9, 8, 7] },
        ]);
        assert!(matches!(res1[0], RpcResponse::Welcome { version: WORKSPACE_RPC_VERSION }));
        assert!(matches!(&res1[1], RpcResponse::FsListing { req: 1, listing } if listing.entries.len() == 2));
        let version = match &res1[2] {
            RpcResponse::FileReadOk { req: 2, file } => {
                assert_eq!(file.text, "v1");
                file.version
            }
            other => panic!("unexpected: {other:?}"),
        };
        assert!(matches!(&res1[3], RpcResponse::FileBytes { req: 3, bytes } if bytes == &[0, 1, 2, 255]));
        assert!(matches!(&res1[4], RpcResponse::Unit { req: 5 }));
        assert_eq!(std::fs::read(dir.join("atomic.bin")).unwrap(), vec![9, 8, 7]);

        std::fs::write(&file, "external").unwrap();
        let res2 = run_session(&[
            RpcRequest::Hello { version: WORKSPACE_RPC_VERSION },
            RpcRequest::FileWrite {
                req: 4,
                path: file.to_string_lossy().into_owned(),
                text: "mine".into(),
                expected: Some(version),
                force: false,
            },
        ]);
        assert!(matches!(res2[1], RpcResponse::FileWrite { req: 4, outcome: crate::RpcWriteOutcome::Conflict { .. } }));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "external");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exec_children_die_with_their_worker() {
        let pid = std::thread::spawn(|| {
            let child = exec_command(Path::new("sleep"), &["30".to_owned()]).spawn().unwrap();
            child.id() as i32
        })
        .join()
        .unwrap();
        let start = Instant::now();
        // Reap if it is our zombie; `kill(pid, 0)` fails once it is gone.
        while unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) } == 0 && unsafe { libc::kill(pid, 0) } == 0 {
            assert!(start.elapsed() < Duration::from_secs(5), "exec child outlived the thread that spawned it");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn rpc_rejects_version_mismatch() {
        let res = run_session(&[RpcRequest::Hello { version: WORKSPACE_RPC_VERSION + 99 }]);
        assert_eq!(res.len(), 1);
        assert!(matches!(&res[0], RpcResponse::Error { req: None, message } if message.contains("mismatch")));
    }

    #[test]
    fn rpc_handles_git_and_sysinfo_and_exec() {
        let dir = std::env::temp_dir().join(format!("capy-rpc-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(Command::new("git").args(["init", "-q"]).current_dir(&dir).status().unwrap().success());
        std::fs::write(dir.join("a.txt"), "hi\n").unwrap();

        let snap = Sampler::default().sample();
        assert!(snap.cores >= 1);
        let status = git::status(&dir).unwrap().expect("git repo");
        assert_eq!(status.entries.len(), 1);
        let exec = run_exec(&["echo".into(), "ok".into()], Some(dir.to_str().unwrap())).unwrap();
        assert_eq!(exec.code, Some(0));
        assert_eq!(exec.stdout.trim(), "ok");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
