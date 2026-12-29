//! Saved terminal recovery metadata and scrollback cache under `$XDG_STATE_HOME/capy/terminals/`.
//!
//! Written by `capyd` (`sessions.json` + `<session_id>.ansi`, mode `0600`) and read/cleared by the
//! UI when a terminal panel reconnects after a reboot or daemon restart.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

pub const SESSIONS_FILE: &str = "sessions.json";
pub const MAX_SAVED_SESSIONS: usize = 64;

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedTerminalSession {
    pub session_id: u64,
    pub cwd: Option<PathBuf>,
    pub agent: Option<String>,
    pub conversation_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_dir: Option<PathBuf>,
    pub saved_unix: u64,
    #[serde(default)]
    pub has_scrollback: bool,
}

pub struct TerminalRecoveryStore {
    dir: PathBuf,
    lock: Mutex<()>,
}

impl TerminalRecoveryStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, lock: Mutex::new(()) }
    }

    pub fn dir(&self) -> &PathBuf {
        &self.dir
    }

    pub fn load_all(&self) -> Vec<SavedTerminalSession> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        self.load_all_locked()
    }

    pub fn get(&self, session_id: u64) -> Option<SavedTerminalSession> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let found = self.load_all_locked().into_iter().find(|s| s.session_id == session_id);
        if found.is_some() {
            return found;
        }
        // Even if no agent metadata was saved, a standalone scrollback snapshot may exist.
        if self.scrollback_path(session_id).is_file() {
            return Some(SavedTerminalSession {
                session_id,
                cwd: None,
                agent: None,
                conversation_id: None,
                config_dir: None,
                saved_unix: 0,
                has_scrollback: true,
            });
        }
        None
    }

    pub fn remove(&self, session_id: u64) -> io::Result<()> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = fs::remove_file(self.scrollback_path(session_id));
        let path = self.dir.join(SESSIONS_FILE);
        if !path.exists() {
            return Ok(());
        }
        let remaining: Vec<SavedTerminalSession> = self
            .load_all_locked()
            .into_iter()
            .filter(|s| s.session_id != session_id)
            .collect();
        if remaining.is_empty() {
            let _ = fs::remove_file(&path);
            return Ok(());
        }
        let json = serde_json::to_vec(&remaining).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        write_atomic_0600(&self.dir, &path, &json)
    }

    /// Deletes all saved recovery metadata and scrollback files under `$XDG_STATE_HOME/capy/terminals/`.
    pub fn clear_all(&self) -> io::Result<usize> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let entries = match fs::read_dir(&self.dir) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let mut removed = 0usize;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    fn load_all_locked(&self) -> Vec<SavedTerminalSession> {
        let path = self.dir.join(SESSIONS_FILE);
        let Ok(text) = fs::read_to_string(&path) else {
            return Vec::new();
        };
        let Ok(mut list) = serde_json::from_str::<Vec<SavedTerminalSession>>(&text) else {
            return Vec::new();
        };
        list.truncate(MAX_SAVED_SESSIONS);
        for item in &mut list {
            item.has_scrollback = self.scrollback_path(item.session_id).is_file();
        }
        list
    }

    fn scrollback_path(&self, session_id: u64) -> PathBuf {
        self.dir.join(format!("{session_id}.ansi"))
    }
}

fn write_atomic_0600(dir: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("recovery");
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{name}.tmp-{}-{seq}", std::process::id()));
    let write_res = (|| -> io::Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store() -> (TerminalRecoveryStore, PathBuf) {
        let dir = std::env::temp_dir().join(format!("capy-rec-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        (TerminalRecoveryStore::new(dir.clone()), dir)
    }

    #[test]
    fn loads_gets_removes_and_clears_recovery_files() {
        let (store, dir) = temp_store();
        let entry1 = SavedTerminalSession {
            session_id: 42,
            cwd: Some(PathBuf::from("/tmp")),
            agent: Some("claude".into()),
            conversation_id: Some("abc-123".into()),
            config_dir: None,
            saved_unix: 100,
            has_scrollback: false,
        };
        let entry2 = SavedTerminalSession {
            session_id: 43,
            cwd: Some(PathBuf::from("/tmp")),
            agent: Some("agy".into()),
            conversation_id: Some("def-456".into()),
            config_dir: Some(PathBuf::from("/data/agy")),
            saved_unix: 101,
            has_scrollback: false,
        };
        fs::write(dir.join(SESSIONS_FILE), serde_json::to_vec(&vec![entry1, entry2]).unwrap()).unwrap();
        fs::write(dir.join("42.ansi"), b"hello").unwrap();

        let got = store.get(42).expect("saved entry");
        assert_eq!(got.agent.as_deref(), Some("claude"));
        assert_eq!(got.conversation_id.as_deref(), Some("abc-123"));
        assert!(got.has_scrollback);

        store.remove(42).unwrap();
        assert!(store.get(42).is_none());
        assert!(!dir.join("42.ansi").exists());
        assert!(store.get(43).is_some());
        let mode = fs::metadata(dir.join(SESSIONS_FILE)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        store.remove(43).unwrap();
        assert!(!dir.join(SESSIONS_FILE).exists());

        // Standalone scrollback without sessions.json is also detected and cleared.
        fs::write(dir.join("99.ansi"), b"tail").unwrap();
        let solo = store.get(99).expect("scrollback-only");
        assert!(solo.has_scrollback);
        assert!(solo.agent.is_none());
        assert_eq!(store.clear_all().unwrap(), 1);
        assert!(store.get(99).is_none());

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_sessions_json_does_not_fail() {
        let (store, dir) = temp_store();
        fs::write(dir.join(SESSIONS_FILE), "{broken").unwrap();
        assert!(store.load_all().is_empty());
        assert!(store.get(1).is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_old_sessions_without_config_dir_and_skips_it_when_none() {
        let (store, dir) = temp_store();
        fs::write(
            dir.join(SESSIONS_FILE),
            r#"[{"session_id":42,"cwd":"/tmp","agent":"claude","conversation_id":"abc-123","saved_unix":100,"has_scrollback":false}]"#,
        )
        .unwrap();
        let old = store.get(42).expect("old session is read");
        assert_eq!(old.conversation_id.as_deref(), Some("abc-123"));
        assert_eq!(old.config_dir, None);
        let without = SavedTerminalSession {
            session_id: 50,
            cwd: None,
            agent: Some("claude".into()),
            conversation_id: None,
            config_dir: None,
            saved_unix: 1,
            has_scrollback: false,
        };
        assert!(!serde_json::to_string(&without).unwrap().contains("config_dir"));
        let with = SavedTerminalSession { config_dir: Some(PathBuf::from("/data/claude")), ..without };
        assert!(serde_json::to_string(&with).unwrap().contains("config_dir"));
        fs::remove_dir_all(dir).unwrap();
    }
}
