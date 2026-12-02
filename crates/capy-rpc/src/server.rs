//! Stateless workspace RPC server run by `capyd --workspace-stdio`.

use std::collections::HashMap;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

use capy_core::files;
use capy_core::fs::{self, DirWatcher};
use capy_core::index::FileIndex;
use capy_core::search;

use crate::{read_msg, write_msg, RpcRequest, RpcResponse, MAX_BINARY_BYTES, WORKSPACE_RPC_VERSION};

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

    let index = Arc::new(FileIndex::default());
    let searches: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>> = Arc::new(Mutex::new(HashMap::new()));

    while let Ok(req) = read_msg::<_, RpcRequest>(&mut input) {
        handle(req, &tx, dir_watcher.as_ref(), file_watcher.as_ref(), &index, &searches);
    }

    cancel_all(&searches);
    drop(dir_watcher);
    drop(file_watcher);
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

fn handle(
    msg: RpcRequest,
    tx: &Sender<RpcResponse>,
    dir_watcher: Option<&DirWatcher>,
    file_watcher: Option<&DirWatcher>,
    index: &Arc<FileIndex>,
    searches: &Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>>,
) {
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
        RpcRequest::FsTrash { req, path } => match fs::trash(Path::new(&path)) {
            Ok(()) => {
                let _ = tx.send(RpcResponse::Unit { req });
            }
            Err(message) => {
                let _ = tx.send(RpcResponse::Error { req: Some(req), message });
            }
        },
        RpcRequest::FsWatch { dirs } => {
            if let Some(w) = dir_watcher {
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
            if let Some(w) = file_watcher {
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
        RpcRequest::IndexSearch { req, root, query } => {
            let idx = index.clone();
            let tx = tx.clone();
            std::thread::spawn(move || {
                let results = idx.search(Path::new(&root), &query);
                let _ = tx.send(RpcResponse::IndexResults { req, results });
            });
        }
        RpcRequest::IndexInvalidate => index.invalidate(),
        RpcRequest::SearchStart { id, root, query, options } => {
            let cancel = Arc::new(AtomicBool::new(false));
            {
                let mut running = searches.lock().unwrap_or_else(|e| e.into_inner());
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
        RpcRequest::SearchCancel => cancel_all(searches),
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

        // External modification causes a conflict when writing with stale expected version.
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
    fn rpc_rejects_version_mismatch() {
        let res = run_session(&[RpcRequest::Hello { version: WORKSPACE_RPC_VERSION + 99 }]);
        assert_eq!(res.len(), 1);
        assert!(matches!(&res[0], RpcResponse::Error { req: None, message } if message.contains("mismatch")));
    }
}
