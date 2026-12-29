//! Recovery persistence for `capyd`: tracks active coding-agent conversation IDs and terminal
//! scrollback under `$XDG_STATE_HOME/capy/terminals/` so sessions can be resumed after an OS
//! shutdown or daemon restart.

use std::collections::HashMap;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use capy_agents::{clean_conversation_id, match_flag_value, modified_unix, AgentProcess};
use serde::{Deserialize, Serialize};

pub const SESSIONS_FILE: &str = "sessions.json";
pub const MAX_SAVED_SESSIONS: usize = 64;
pub const MAX_RESTORE_LINES: usize = 2_000;
pub const MAX_RESTORE_BYTES: usize = 512 * 1024;
pub const RESTORE_ENV_KEY: &str = "CAPY_RESTORE_SESSION";
pub const RESTORE_BANNER: &[u8] = "\r\n\x1b[2m────────────────────\x1b[0m\r\n".as_bytes();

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
}

impl SavedTerminalSession {
    fn same_content(&self, other: &Self) -> bool {
        self.session_id == other.session_id
            && self.cwd == other.cwd
            && self.agent == other.agent
            && self.conversation_id == other.conversation_id
            && self.config_dir == other.config_dir
    }
}

pub fn default_recovery_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .map(|base| base.join("capy"))
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/capy-{}", unsafe { libc::geteuid() })))
        .join("terminals")
}

pub fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Strips ANSI CSI/OSC escape sequences from PTY output before pattern matching.
pub fn strip_ansi(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            if c == '\r' || c == '\n' || !c.is_control() {
                out.push(c);
            }
            continue;
        }
        match chars.peek().copied() {
            Some('[') => {
                chars.next();
                for ch in chars.by_ref() {
                    if ('@'..='~').contains(&ch) {
                        break;
                    }
                }
            }
            Some(']') => {
                chars.next();
                while let Some(ch) = chars.next() {
                    if ch == '\x07' || (ch == '\x1b' && chars.peek() == Some(&'\\')) {
                        if ch == '\x1b' {
                            chars.next();
                        }
                        break;
                    }
                }
            }
            Some(_) => {
                chars.next();
            }
            None => {}
        }
    }
    out
}

/// Layer 1: extracts `(agent, conversation_id)` from agent exit/resume messages printed to the PTY
/// (e.g. `agy --conversation=<uuid>`, `claude --resume <uuid>`, `codex resume <uuid>`, `opencode -s <id>`).
pub fn extract_resume_from_output(text: &str) -> Option<(String, String)> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut found = None;
    for i in 0..tokens.len() {
        let base = tokens[i].rsplit('/').next().unwrap_or(tokens[i]);
        let next = tokens.get(i + 1).copied();
        let next2 = tokens.get(i + 2).copied();
        let candidate = match base {
            "agy" | "antigravity" => match_flag_value(next, next2, &["--conversation", "-r"]).map(|id| ("agy", id)),
            "claude" => match_flag_value(next, next2, &["--resume", "-r", "--session-id"]).map(|id| ("claude", id)),
            "codex" if next == Some("resume") => next2.and_then(clean_conversation_id).map(|id| ("codex", id)),
            "opencode" => match_flag_value(next, next2, &["--session", "-s"]).map(|id| ("opencode", id)),
            _ => None,
        };
        if let Some((agent, id)) = candidate {
            found = Some((agent.to_string(), id));
        }
    }
    found
}

/// Builds the agent process view from `/proc`, reading only the agent's own configuration variable.
pub fn read_agent_process(agent: &str, pgid: i32, since_unix: u64) -> Option<AgentProcess> {
    let pid = u32::try_from(pgid).ok().filter(|pid| *pid > 0)?;
    let proc_dir = format!("/proc/{pid}");
    let start_time = fs::read_to_string(format!("{proc_dir}/stat"))
        .ok()
        .and_then(|stat| parse_stat_start_time(&stat));
    let args = fs::read(format!("{proc_dir}/cmdline"))
        .ok()
        .map(|raw| {
            raw.split(|b| *b == 0)
                .filter(|a| !a.is_empty())
                .map(|a| String::from_utf8_lossy(a).into_owned())
                .collect()
        })
        .unwrap_or_default();
    let open_files = fs::read_dir(format!("{proc_dir}/fd"))
        .ok()
        .map(|entries| entries.flatten().take(256).filter_map(|e| fs::read_link(e.path()).ok()).collect())
        .unwrap_or_default();
    let cwd = fs::read_link(format!("{proc_dir}/cwd")).ok();
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let config_env = capy_agents::find(agent)
        .and_then(|spec| spec.config.as_ref())
        .and_then(|config| read_env_value(pid, &config.env));
    Some(AgentProcess { pid, start_time, args, open_files, cwd, home, config_env, since_unix })
}

fn parse_stat_start_time(stat: &str) -> Option<String> {
    let after_comm = stat.rsplit_once(')')?.1;
    after_comm.split_whitespace().nth(19).map(str::to_string)
}

fn read_env_value(pid: u32, key: &str) -> Option<String> {
    let file = fs::File::open(format!("/proc/{pid}/environ")).ok()?;
    let mut reader = BufReader::new(file);
    let mut entry = Vec::new();
    loop {
        entry.clear();
        if reader.read_until(0, &mut entry).ok()? == 0 {
            return None;
        }
        if entry.last() == Some(&0) {
            entry.pop();
        }
        let Some(pos) = entry.iter().position(|&b| b == b'=') else { continue };
        if &entry[..pos] != key.as_bytes() {
            continue;
        }
        return Some(String::from_utf8_lossy(&entry[pos + 1..]).into_owned());
    }
}

/// Thread-safe persistence under `$XDG_STATE_HOME/capy/terminals/`.
pub struct RecoveryStore {
    dir: PathBuf,
    lock: Mutex<()>,
}

impl RecoveryStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, lock: Mutex::new(()) }
    }

    pub fn upsert_many(&self, entries: &[SavedTerminalSession]) {
        if entries.is_empty() {
            return;
        }
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut map = self.read_map();
        let mut changed = false;
        for entry in entries {
            if map.get(&entry.session_id).is_none_or(|prev| !prev.same_content(entry)) {
                map.insert(entry.session_id, entry.clone());
                changed = true;
            }
        }
        if changed {
            self.write_map(&map);
        }
    }

    pub fn remove_session(&self, session_id: u64) {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = fs::remove_file(self.scrollback_path(session_id));
        let mut map = self.read_map();
        if map.remove(&session_id).is_some() {
            self.write_map(&map);
        }
    }

    pub fn get_session(&self, session_id: u64) -> Option<capy_proto::SavedSessionInfo> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let has_scrollback = self.scrollback_path(session_id).is_file();
        if let Some(entry) = self.read_map().remove(&session_id) {
            return Some(capy_proto::SavedSessionInfo {
                session_id: entry.session_id,
                cwd: entry.cwd,
                agent: entry.agent,
                conversation_id: entry.conversation_id,
                config_dir: entry.config_dir,
                saved_unix: entry.saved_unix,
                has_scrollback,
            });
        }
        if has_scrollback {
            return Some(capy_proto::SavedSessionInfo {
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

    pub fn clear_all(&self) -> u64 {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(entries) = fs::read_dir(&self.dir) else { return 0 };
        let mut removed = 0u64;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
        removed
    }

    pub fn write_scrollback(&self, session_id: u64, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        if self.prepare_dir().is_err() {
            return;
        }
        let capped = if bytes.len() > MAX_RESTORE_BYTES { &bytes[bytes.len() - MAX_RESTORE_BYTES..] } else { bytes };
        if write_atomic_0600(&self.scrollback_path(session_id), capped).is_ok() {
            self.prune_scrollback_files();
        }
    }

    pub fn take_scrollback(&self, session_id: u64) -> Option<Vec<u8>> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let path = self.scrollback_path(session_id);
        let bytes = fs::read(&path).ok()?;
        let _ = fs::remove_file(&path);
        if bytes.is_empty() {
            return None;
        }
        let capped = if bytes.len() > MAX_RESTORE_BYTES { bytes[bytes.len() - MAX_RESTORE_BYTES..].to_vec() } else { bytes };
        Some(capped)
    }

    fn scrollback_path(&self, session_id: u64) -> PathBuf {
        self.dir.join(format!("{session_id}.ansi"))
    }

    fn prepare_dir(&self) -> std::io::Result<()> {
        DirBuilder::new().recursive(true).mode(0o700).create(&self.dir)?;
        let meta = fs::symlink_metadata(&self.dir)?;
        if !meta.is_dir() || meta.uid() != unsafe { libc::geteuid() } {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "recovery dir not owned by user"));
        }
        fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700))
    }

    fn read_map(&self) -> HashMap<u64, SavedTerminalSession> {
        let Ok(text) = fs::read_to_string(self.dir.join(SESSIONS_FILE)) else {
            return HashMap::new();
        };
        let Ok(list) = serde_json::from_str::<Vec<SavedTerminalSession>>(&text) else {
            return HashMap::new();
        };
        list.into_iter().map(|s| (s.session_id, s)).collect()
    }

    fn write_map(&self, map: &HashMap<u64, SavedTerminalSession>) {
        let path = self.dir.join(SESSIONS_FILE);
        if map.is_empty() {
            let _ = fs::remove_file(&path);
            return;
        }
        if self.prepare_dir().is_err() {
            return;
        }
        let mut list: Vec<SavedTerminalSession> = map.values().cloned().collect();
        list.sort_by(|a, b| b.saved_unix.cmp(&a.saved_unix).then_with(|| b.session_id.cmp(&a.session_id)));
        if list.len() > MAX_SAVED_SESSIONS {
            for evicted in list.drain(MAX_SAVED_SESSIONS..) {
                let _ = fs::remove_file(self.scrollback_path(evicted.session_id));
            }
        }
        if let Ok(json) = serde_json::to_vec(&list) {
            let _ = write_atomic_0600(&path, &json);
        }
    }

    fn prune_scrollback_files(&self) {
        let Ok(entries) = fs::read_dir(&self.dir) else { return };
        let mut files: Vec<(u64, PathBuf)> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("ansi"))
            .map(|p| (modified_unix(&p).unwrap_or(0), p))
            .collect();
        if files.len() <= MAX_SAVED_SESSIONS {
            return;
        }
        files.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, stale) in files.drain(MAX_SAVED_SESSIONS..) {
            let _ = fs::remove_file(stale);
        }
    }
}

fn write_atomic_0600(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no parent"))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("recovery");
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{name}.tmp-{}-{seq}", std::process::id()));
    let write_res = (|| -> std::io::Result<()> {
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

    #[test]
    fn parses_resume_commands_from_pty_output() {
        let agy = strip_ansi(b"\x1b[2mResume with -c (or command below):\x1b[0m\r\nagy --conversation=ea76772b-dbb3-4faf-a83f-9ce3154b3c1d\r\n");
        assert_eq!(
            extract_resume_from_output(&agy),
            Some(("agy".into(), "ea76772b-dbb3-4faf-a83f-9ce3154b3c1d".into()))
        );
        assert_eq!(
            extract_resume_from_output("Resume this session with:\nclaude --resume 60af962b-4435-4ca4-aaaf-c4bf7930978f"),
            Some(("claude".into(), "60af962b-4435-4ca4-aaaf-c4bf7930978f".into()))
        );
        assert_eq!(
            extract_resume_from_output("codex resume 01a1e434-5bb5-7de3-bae9-756fdfb7b8a7"),
            Some(("codex".into(), "01a1e434-5bb5-7de3-bae9-756fdfb7b8a7".into()))
        );
        assert_eq!(
            extract_resume_from_output("opencode -s ses_abc123"),
            Some(("opencode".into(), "ses_abc123".into()))
        );
        assert_eq!(extract_resume_from_output("codex resume --last"), None);
    }

    #[test]
    fn persists_with_0600_and_skips_empty_config_dir() {
        let root = std::env::temp_dir().join(format!("capyd-rec-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = fs::remove_dir_all(&root);
        let store = RecoveryStore::new(root.join("terminals"));
        store.upsert_many(&[SavedTerminalSession {
            session_id: 7,
            cwd: Some(PathBuf::from("/tmp/proj")),
            agent: Some("claude".into()),
            conversation_id: Some("60af962b-4435-4ca4-aaaf-c4bf7930978f".into()),
            config_dir: None,
            saved_unix: 10,
        }]);
        store.write_scrollback(7, b"hello\r\n");
        let sessions = fs::read_to_string(root.join("terminals/sessions.json")).unwrap();
        assert!(!sessions.contains("config_dir"));
        let mode = fs::metadata(root.join("terminals/sessions.json")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(store.take_scrollback(7).as_deref(), Some(b"hello\r\n".as_slice()));
        assert_eq!(store.take_scrollback(7), None);
        store.remove_session(7);
        assert!(!root.join("terminals/sessions.json").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn reads_old_sessions_without_config_dir_and_returns_it_when_present() {
        let root = std::env::temp_dir().join(format!("capyd-rec-old-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("terminals");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(SESSIONS_FILE),
            r#"[{"session_id":77,"cwd":"/tmp","agent":"claude","conversation_id":"conv-77","saved_unix":1000}]"#,
        )
        .unwrap();
        let store = RecoveryStore::new(dir);
        let old = store.get_session(77).expect("old session is read");
        assert_eq!(old.conversation_id.as_deref(), Some("conv-77"));
        assert_eq!(old.config_dir, None);
        store.upsert_many(&[SavedTerminalSession {
            session_id: 78,
            cwd: None,
            agent: Some("claude".into()),
            conversation_id: None,
            config_dir: Some(PathBuf::from("/data/claude")),
            saved_unix: 1001,
        }]);
        assert_eq!(store.get_session(78).and_then(|s| s.config_dir), Some(PathBuf::from("/data/claude")));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn parses_proc_stat_start_time_after_the_command_name() {
        let stat = "42 (claude (x)) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 777 21";
        assert_eq!(parse_stat_start_time(stat).as_deref(), Some("777"));
    }
}
