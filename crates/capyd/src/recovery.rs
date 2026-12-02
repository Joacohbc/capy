//! Recovery persistence for `capyd`: tracks active coding-agent conversation IDs and terminal
//! scrollback under `$XDG_STATE_HOME/capy/terminals/` so sessions can be resumed after an OS
//! shutdown or daemon restart.

use std::collections::HashMap;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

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
    pub saved_unix: u64,
}

impl SavedTerminalSession {
    fn same_content(&self, other: &Self) -> bool {
        self.session_id == other.session_id
            && self.cwd == other.cwd
            && self.agent == other.agent
            && self.conversation_id == other.conversation_id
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

/// Validates a conversation/session ID so only safe identifier characters are persisted.
pub fn clean_conversation_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches(|c| matches!(c, '"' | '\'' | ',' | ';' | '.' | ')' | ']'));
    if trimmed.is_empty() || trimmed.len() > 128 || trimmed.starts_with('-') {
        return None;
    }
    if trimmed.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        Some(trimmed.to_string())
    } else {
        None
    }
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
            "claude" => match_flag_value(next, next2, &["--resume", "--session-id"]).map(|id| ("claude", id)),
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

fn match_flag_value(arg1: Option<&str>, arg2: Option<&str>, flags: &[&str]) -> Option<String> {
    let a1 = arg1?;
    for flag in flags {
        if a1 == *flag {
            return arg2.and_then(clean_conversation_id);
        }
        if let Some(rest) = a1.strip_prefix(flag).and_then(|r| r.strip_prefix('=')) {
            return clean_conversation_id(rest);
        }
    }
    None
}

/// Layer 2: extracts a conversation ID from an agent's `/proc/<pid>/cmdline` argv.
pub fn extract_from_cmdline(agent: &str, args: &[String]) -> Option<String> {
    for i in 0..args.len() {
        let a = args[i].as_str();
        let next = args.get(i + 1).map(String::as_str);
        let hit = match agent {
            "claude" => match_flag_value(Some(a), next, &["--resume", "--session-id"]),
            "agy" => match_flag_value(Some(a), next, &["--conversation", "-r"]),
            "opencode" => match_flag_value(Some(a), next, &["--session", "-s"]),
            "codex" if a == "resume" => next.and_then(clean_conversation_id),
            _ => None,
        };
        if hit.is_some() {
            return hit;
        }
    }
    None
}

/// Layer 3: extracts a conversation ID from open file descriptor targets (`/proc/<pid>/fd/*`).
pub fn extract_from_fd_paths(agent: &str, targets: &[PathBuf]) -> Option<String> {
    for path in targets {
        let s = path.to_string_lossy();
        match agent {
            "claude" => {
                if s.contains("/.claude/projects/") && s.ends_with(".jsonl") {
                    if let Some(id) = path.file_stem().and_then(|x| x.to_str()).and_then(looks_like_uuid) {
                        return Some(id);
                    }
                }
            }
            "agy" => {
                if let Some(rest) = s.split("/.gemini/antigravity-cli/brain/").nth(1) {
                    if let Some(seg) = rest.split('/').next().and_then(looks_like_uuid) {
                        return Some(seg);
                    }
                }
            }
            "codex" => {
                if s.contains("/.codex/sessions/") && s.ends_with(".jsonl") {
                    if let Some(stem) = path.file_stem().and_then(|x| x.to_str()) {
                        if let Some(id) = extract_trailing_uuid(stem) {
                            return Some(id);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    None
}

/// Layer 4: fallback scan of the agent's session directory for the newest file/dir modified since `since_unix`.
pub fn find_recent_on_disk(agent: &str, home: &Path, cwd: Option<&Path>, since_unix: u64) -> Option<String> {
    let min_mtime = since_unix.saturating_sub(2);
    match agent {
        "claude" => {
            let encoded = encode_claude_cwd(cwd?);
            let dir = home.join(".claude/projects").join(encoded);
            newest_entry(&dir, min_mtime, |p| {
                if p.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                    return None;
                }
                p.file_stem().and_then(|s| s.to_str()).and_then(looks_like_uuid)
            })
        }
        "agy" => {
            let dir = home.join(".gemini/antigravity-cli/brain");
            newest_entry(&dir, min_mtime, |p| {
                if !p.is_dir() {
                    return None;
                }
                p.file_name().and_then(|s| s.to_str()).and_then(looks_like_uuid)
            })
        }
        "codex" => {
            let root = home.join(".codex/sessions");
            let year = newest_subdir(&root)?;
            let month = newest_subdir(&year)?;
            let day = newest_subdir(&month)?;
            newest_entry(&day, min_mtime, |p| {
                if p.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                    return None;
                }
                p.file_stem().and_then(|s| s.to_str()).and_then(extract_trailing_uuid)
            })
        }
        _ => None,
    }
}

/// Runs Layers 2 -> 3 -> 4 for a live foreground agent process group.
pub fn detect_live_conversation_id(agent: &str, pgid: i32, cwd: Option<&Path>, since_unix: u64) -> Option<String> {
    if let Ok(raw) = fs::read(format!("/proc/{pgid}/cmdline")) {
        let args: Vec<String> = raw
            .split(|b| *b == 0)
            .filter(|a| !a.is_empty())
            .map(|a| String::from_utf8_lossy(a).into_owned())
            .collect();
        if let Some(id) = extract_from_cmdline(agent, &args) {
            return Some(id);
        }
    }
    if let Ok(entries) = fs::read_dir(format!("/proc/{pgid}/fd")) {
        let targets: Vec<PathBuf> = entries
            .flatten()
            .take(256)
            .filter_map(|e| fs::read_link(e.path()).ok())
            .collect();
        if let Some(id) = extract_from_fd_paths(agent, &targets) {
            return Some(id);
        }
    }
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    find_recent_on_disk(agent, &home, cwd, since_unix)
}

fn encode_claude_cwd(cwd: &Path) -> String {
    cwd.to_string_lossy()
        .chars()
        .map(|c| if c == '/' || c == '.' { '-' } else { c })
        .collect()
}

fn looks_like_uuid(s: &str) -> Option<String> {
    if s.len() != 36 {
        return None;
    }
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        let is_dash = matches!(i, 8 | 13 | 18 | 23);
        if is_dash && b != b'-' {
            return None;
        }
        if !is_dash && !b.is_ascii_hexdigit() {
            return None;
        }
    }
    Some(s.to_string())
}

fn extract_trailing_uuid(stem: &str) -> Option<String> {
    if stem.len() < 36 {
        return None;
    }
    looks_like_uuid(&stem[stem.len() - 36..])
}

fn mtime_unix(path: &Path) -> Option<u64> {
    fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

fn newest_entry<F: Fn(&Path) -> Option<String>>(dir: &Path, min_mtime: u64, extract: F) -> Option<String> {
    let entries = fs::read_dir(dir).ok()?;
    let mut best: Option<(u64, String)> = None;
    for entry in entries.flatten().take(2_000) {
        let path = entry.path();
        let Some(id) = extract(&path) else { continue };
        let Some(mt) = mtime_unix(&path) else { continue };
        if mt < min_mtime {
            continue;
        }
        if best.as_ref().is_none_or(|(b, _)| mt > *b) {
            best = Some((mt, id));
        }
    }
    best.map(|(_, id)| id)
}

fn newest_subdir(dir: &Path) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.pop()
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
            .map(|p| (mtime_unix(&p).unwrap_or(0), p))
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
    fn extracts_from_cmdline_and_fd_targets() {
        assert_eq!(
            extract_from_cmdline("claude", &["claude".into(), "--resume".into(), "abc-123".into()]),
            Some("abc-123".into())
        );
        assert_eq!(
            extract_from_cmdline("agy", &["agy".into(), "--conversation=ea76772b-dbb3-4faf-a83f-9ce3154b3c1d".into()]),
            Some("ea76772b-dbb3-4faf-a83f-9ce3154b3c1d".into())
        );
        assert_eq!(
            extract_from_fd_paths("claude", &[PathBuf::from("/home/u/.claude/projects/-home-u/60af962b-4435-4ca4-aaaf-c4bf7930978f.jsonl")]),
            Some("60af962b-4435-4ca4-aaaf-c4bf7930978f".into())
        );
        assert_eq!(
            extract_from_fd_paths("agy", &[PathBuf::from("/home/u/.gemini/antigravity-cli/brain/ea76772b-dbb3-4faf-a83f-9ce3154b3c1d/transcript.jsonl")]),
            Some("ea76772b-dbb3-4faf-a83f-9ce3154b3c1d".into())
        );
        assert_eq!(
            extract_from_fd_paths("codex", &[PathBuf::from("/home/u/.codex/sessions/2026/11/16/rollout-2026-11-16T08-53-19-01a1e434-5bb5-7de3-bae9-756fdfb7b8a7.jsonl")]),
            Some("01a1e434-5bb5-7de3-bae9-756fdfb7b8a7".into())
        );
    }

    #[test]
    fn rejects_unsafe_conversation_ids() {
        assert_eq!(clean_conversation_id("ok_id-123"), Some("ok_id-123".into()));
        assert_eq!(clean_conversation_id("--flag"), None);
        assert_eq!(clean_conversation_id("a;rm -rf /"), None);
        assert_eq!(clean_conversation_id("../escape"), None);
        assert_eq!(clean_conversation_id(&"a".repeat(200)), None);
    }

    #[test]
    fn finds_recent_session_on_disk_and_persists_with_0600() {
        let root = std::env::temp_dir().join(format!("capyd-rec-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = fs::remove_dir_all(&root);
        let claude_dir = root.join(".claude/projects/-tmp-proj");
        fs::create_dir_all(&claude_dir).unwrap();
        let uuid = "60af962b-4435-4ca4-aaaf-c4bf7930978f";
        fs::write(claude_dir.join(format!("{uuid}.jsonl")), b"{}").unwrap();
        assert_eq!(
            find_recent_on_disk("claude", &root, Some(Path::new("/tmp/proj")), now_unix()),
            Some(uuid.into())
        );

        let store = RecoveryStore::new(root.join("terminals"));
        store.upsert_many(&[SavedTerminalSession {
            session_id: 7,
            cwd: Some(PathBuf::from("/tmp/proj")),
            agent: Some("claude".into()),
            conversation_id: Some(uuid.into()),
            saved_unix: 10,
        }]);
        store.write_scrollback(7, b"hello\r\n");
        let mode = fs::metadata(root.join("terminals/sessions.json")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(store.take_scrollback(7).as_deref(), Some(b"hello\r\n".as_slice()));
        assert_eq!(store.take_scrollback(7), None);
        store.remove_session(7);
        assert!(!root.join("terminals/sessions.json").exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
