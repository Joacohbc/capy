//! Workspace RPC worker run by `capyd --workspace-stdio`: dispatches typed [`Call`]s to
//! [`LocalWorkspace`] (the same code the UI runs for local spaces), keeps the watch
//! subscriptions and streams searches.

use std::collections::HashMap;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use capy_core::fs::DirWatcher;
use capy_core::git;
use capy_core::search;

use crate::local::LocalWorkspace;
use crate::poll::{Emit, Poller};
use crate::{read_msg, write_msg, Call, RpcRequest, RpcResponse, WORKSPACE_RPC_VERSION};

/// Shorter than the client's RPC timeout (30 s), so a slow command is reported as such instead
/// of as a lost reply.
pub const REMOTE_EXEC_TIMEOUT: Duration = Duration::from_secs(20);

struct WorkerCtx {
    tx: Sender<RpcResponse>,
    workspace: Arc<LocalWorkspace>,
    dir_watcher: Option<DirWatcher>,
    file_watcher: Option<DirWatcher>,
    git_watcher: Option<DirWatcher>,
    git_roots: Vec<PathBuf>,
    searches: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>>,
    /// Dropped with the worker, which stops every sampler and its wake command.
    poller: Poller,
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

    let workspace = Arc::new(LocalWorkspace::new(REMOTE_EXEC_TIMEOUT));
    let poll_tx = tx.clone();
    let emit: Emit = Arc::new(move |key, result| {
        let _ = poll_tx.send(RpcResponse::Polled { key: key.to_owned(), result });
    });
    let mut ctx = WorkerCtx {
        tx: tx.clone(),
        poller: Poller::new(workspace.clone(), emit),
        workspace,
        dir_watcher,
        file_watcher,
        git_watcher,
        git_roots: Vec::new(),
        searches: Arc::new(Mutex::new(HashMap::new())),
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

/// Each call runs on its own thread: a slow `git push` or `docker` never blocks the explorer.
fn spawn_call(ctx: &WorkerCtx, req: u64, call: Call) {
    let tx = ctx.tx.clone();
    let workspace = ctx.workspace.clone();
    std::thread::spawn(move || {
        let msg = match call.run(&*workspace) {
            Ok(reply) => RpcResponse::Reply { req, reply },
            Err(message) => RpcResponse::Error { req: Some(req), message },
        };
        let _ = tx.send(msg);
    });
}

fn handle(msg: RpcRequest, ctx: &mut WorkerCtx) {
    match msg {
        RpcRequest::Hello { .. } => {}
        RpcRequest::Call { req, call } => spawn_call(ctx, req, call),
        RpcRequest::FsWatch { dirs } => {
            if let Some(w) = &ctx.dir_watcher {
                w.set(&dirs.into_iter().map(PathBuf::from).collect::<Vec<_>>());
            }
        }
        RpcRequest::FileWatch { paths } => {
            if let Some(w) = &ctx.file_watcher {
                w.set(&capy_core::fs::parent_dirs(&paths));
            }
        }
        RpcRequest::GitWatch { roots } => {
            let next: Vec<PathBuf> = roots.into_iter().map(PathBuf::from).collect();
            if ctx.git_roots != next {
                if let Some(w) = &ctx.git_watcher {
                    w.set(&git::watch_dirs_many(&next));
                }
                ctx.git_roots = next;
            }
        }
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
            let tx = ctx.tx.clone();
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
        RpcRequest::Poll { specs } => ctx.poller.set(specs),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::process::Command;

    use super::*;
    use crate::{Reply, RpcWriteOutcome};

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

    /// Calls run concurrently, so replies are looked up by request id.
    fn reply(responses: &[RpcResponse], id: u64) -> &Reply {
        responses
            .iter()
            .find_map(|r| match r {
                RpcResponse::Reply { req, reply } if *req == id => Some(reply),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no reply {id} in {responses:?}"))
    }

    fn call(req: u64, call: Call) -> RpcRequest {
        RpcRequest::Call { req, call }
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("capy-rpc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn s(p: &std::path::Path) -> String {
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn typed_calls_cover_fs_versioned_writes_and_raw_bytes() {
        let dir = tmp("fs");
        let file = dir.join("hello.txt");
        let bin = dir.join("pic.bin");
        std::fs::write(&file, "v1").unwrap();
        std::fs::write(&bin, [0u8, 1, 2, 255]).unwrap();

        let res = run_session(&[
            RpcRequest::Hello { version: WORKSPACE_RPC_VERSION },
            call(1, Call::FsList { path: s(&dir) }),
            call(2, Call::FileRead { path: s(&file) }),
            call(3, Call::FileBytes { path: s(&bin) }),
            // Calls run concurrently: write where the listing above does not look.
            call(5, Call::WriteBytesAtomic { path: s(&dir.join("out/atomic.bin")), bytes: vec![9, 8, 7] }),
        ]);
        assert!(matches!(res[0], RpcResponse::Welcome { version: WORKSPACE_RPC_VERSION }));
        assert!(matches!(reply(&res, 1), Reply::FsList(listing) if listing.entries.len() == 2));
        let version = match reply(&res, 2) {
            Reply::FileRead(Ok(f)) => {
                assert_eq!(f.text, "v1");
                f.version
            }
            other => panic!("unexpected: {other:?}"),
        };
        assert!(matches!(reply(&res, 3), Reply::FileBytes(bytes) if bytes == &[0, 1, 2, 255]));
        assert!(matches!(reply(&res, 5), Reply::WriteBytesAtomic(())));
        assert_eq!(std::fs::read(dir.join("out/atomic.bin")).unwrap(), vec![9, 8, 7]);

        std::fs::write(&file, "external").unwrap();
        let res = run_session(&[
            RpcRequest::Hello { version: WORKSPACE_RPC_VERSION },
            call(4, Call::FileWrite { path: s(&file), text: "mine".into(), expected: Some(version), force: false }),
            call(6, Call::FileRead { path: s(&dir.join("missing.txt")) }),
        ]);
        assert!(matches!(reply(&res, 4), Reply::FileWrite(RpcWriteOutcome::Conflict { .. })));
        assert!(matches!(reply(&res, 6), Reply::FileRead(Err(crate::RpcReadError::NotFound))));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "external");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn typed_calls_cover_git_sysinfo_and_exec() {
        let dir = tmp("git");
        assert!(Command::new("git").args(["init", "-q"]).current_dir(&dir).status().unwrap().success());
        std::fs::write(dir.join("a.txt"), "hi\n").unwrap();

        let parent = tmp("git-discover");
        let sub = parent.join("nested");
        std::fs::create_dir_all(&sub).unwrap();
        assert!(Command::new("git").args(["init", "-q"]).current_dir(&sub).status().unwrap().success());

        let res = run_session(&[
            RpcRequest::Hello { version: WORKSPACE_RPC_VERSION },
            call(1, Call::GitStatus { dir: s(&dir) }),
            call(2, Call::SysSnapshot {}),
            call(3, Call::Exec { argv: vec!["echo".into(), "ok".into()], cwd: Some(s(&dir)) }),
            call(4, Call::GitFiles { root: s(&dir), paths: vec!["a.txt".into()], action: git::FileAction::Stage }),
            call(5, Call::GitLog { root: s(&dir), branch: "nope-branch".into(), query: String::new(), skip: 0 }),
            call(6, Call::GitDiscover { dir: s(&parent), max_depth: 3 }),
            call(7, Call::GitWorktrees { root: s(&dir) }),
        ]);
        assert!(matches!(reply(&res, 1), Reply::GitStatus(Some(st)) if st.entries.len() == 1));
        assert!(matches!(reply(&res, 2), Reply::SysSnapshot(snap) if snap.cores >= 1));
        assert!(matches!(reply(&res, 3), Reply::Exec(r) if r.code == Some(0) && r.stdout.trim() == "ok"));
        assert!(matches!(reply(&res, 4), Reply::GitFiles(())));
        assert!(res.iter().any(|r| matches!(r, RpcResponse::Error { req: Some(5), .. })), "errors keep their request id");
        assert!(matches!(reply(&res, 6), Reply::GitDiscover(repos) if repos == &vec![s(&sub)]));
        assert!(matches!(reply(&res, 7), Reply::GitWorktrees(wts) if wts.len() == 1 && wts[0].main));

        // Commit two versions and exercise GitRefs / GitCompareFiles / GitCompareDiff / GhPrFiles (local path).
        assert!(Command::new("git").args(["config", "user.name", "test"]).current_dir(&dir).status().unwrap().success());
        assert!(Command::new("git").args(["config", "user.email", "t@t"]).current_dir(&dir).status().unwrap().success());
        assert!(Command::new("git").args(["config", "commit.gpgsign", "false"]).current_dir(&dir).status().unwrap().success());
        assert!(Command::new("git").args(["commit", "-q", "-m", "c1"]).current_dir(&dir).status().unwrap().success());
        let c1 = String::from_utf8_lossy(&Command::new("git").args(["rev-parse", "HEAD"]).current_dir(&dir).output().unwrap().stdout).trim().to_string();
        std::fs::write(dir.join("a.txt"), "hi\nworld\n").unwrap();
        assert!(Command::new("git").args(["commit", "-q", "-am", "c2"]).current_dir(&dir).status().unwrap().success());
        let c2 = String::from_utf8_lossy(&Command::new("git").args(["rev-parse", "HEAD"]).current_dir(&dir).output().unwrap().stdout).trim().to_string();

        let cmp = run_session(&[
            RpcRequest::Hello { version: WORKSPACE_RPC_VERSION },
            call(10, Call::GitRefs { root: s(&dir) }),
            call(11, Call::GitCompareFiles { root: s(&dir), base: c1.clone(), head: c2.clone(), three_dot: false }),
            call(12, Call::GitCompareDiff { root: s(&dir), base: c1.clone(), head: c2.clone(), path: "a.txt".into(), orig: None, three_dot: false }),
            call(13, Call::GhPrFiles { root: s(&dir), number: 1, base_oid: Some(c1.clone()), head_oid: Some(c2.clone()) }),
            call(14, Call::GhPrFileDiff { root: s(&dir), number: 1, base_oid: Some(c1.clone()), head_oid: Some(c2.clone()), path: "a.txt".into(), orig: None }),
            call(15, Call::GitCompareDiffBatch { root: s(&dir), base: c1.clone(), head: c2.clone(), files: vec![git::DiffTarget { path: "a.txt".into(), orig: None }], three_dot: false }),
            call(16, Call::GhPrDiffBatch { root: s(&dir), number: 1, base_oid: Some(c1), head_oid: Some(c2), files: vec![git::DiffTarget { path: "a.txt".into(), orig: None }] }),
        ]);
        assert!(matches!(reply(&cmp, 10), Reply::GitRefs(refs) if !refs.is_empty()));
        assert!(matches!(reply(&cmp, 11), Reply::GitCompareFiles(sum) if sum.files.len() == 1 && sum.files[0].path == "a.txt"));
        assert!(matches!(reply(&cmp, 12), Reply::GitCompareDiff(d) if d.original == "hi\n" && d.modified == "hi\nworld\n"));
        assert!(matches!(reply(&cmp, 13), Reply::GhPrFiles(sum) if !sum.from_patch && sum.files.len() == 1));
        assert!(matches!(reply(&cmp, 14), Reply::GhPrFileDiff(d) if !d.patch_only && d.modified == "hi\nworld\n"));
        assert!(matches!(reply(&cmp, 15), Reply::GitCompareDiffBatch(ds) if ds.len() == 1 && ds[0].modified == "hi\nworld\n"));
        assert!(matches!(reply(&cmp, 16), Reply::GhPrDiffBatch(ds) if ds.len() == 1 && !ds[0].patch_only));

        let _ = std::fs::remove_dir_all(&parent);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rpc_rejects_version_mismatch() {
        let res = run_session(&[RpcRequest::Hello { version: WORKSPACE_RPC_VERSION + 99 }]);
        assert_eq!(res.len(), 1);
        assert!(matches!(&res[0], RpcResponse::Error { req: None, message } if message.contains("mismatch")));
    }
}
