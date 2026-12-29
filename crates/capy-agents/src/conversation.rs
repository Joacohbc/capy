//! Which conversation an agent process is in, from its own records. When in doubt, none: resuming
//! the wrong conversation is worse than asking the agent for its last one.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};

use serde::de::DeserializeOwned;

mod agy;
mod claude;
mod codex;
mod opencode;

const MAX_REGISTRY_BYTES: usize = 64 * 1024;
const MAX_FIRST_LINE_BYTES: usize = 256 * 1024;
const MAX_MAP_BYTES: usize = 1024 * 1024;
const MAX_FOLDER_ENTRIES: usize = 2_000;
const MAX_OPEN_FILES: usize = 2_000;
const MTIME_TOLERANCE: u64 = 2;

/// What is known about a running agent. Built by the caller, so this module reads only the agent's
/// configuration folder.
#[derive(Clone, Debug, Default)]
pub struct AgentProcess {
    pub pid: u32,
    /// Field 22 of `/proc/<pid>/stat`: with the pid, it identifies the process.
    pub start_time: Option<String>,
    pub args: Vec<String>,
    pub open_files: Vec<PathBuf>,
    pub cwd: Option<PathBuf>,
    pub home: PathBuf,
    /// Value of the agent's `config.env` variable in the process.
    pub config_env: Option<String>,
    /// When the agent was first seen; older files on disk belong to other conversations.
    pub since_unix: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The agent's list of running sessions.
    Registry,
    OpenFile,
    Arguments,
    /// The only conversation of its folder touched since the agent started: a deduction.
    Disk,
    /// The resume command the agent printed when it closed.
    Output,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Registry => "registry",
            Self::OpenFile => "openFile",
            Self::Arguments => "arguments",
            Self::Disk => "disk",
            Self::Output => "output",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversation {
    pub id: String,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Lookup {
    Missing,
    Found(Conversation),
    Ambiguous,
}

impl Lookup {
    pub(crate) fn from_option(id: Option<String>, source: Source) -> Self {
        match id {
            Some(id) => Self::Found(Conversation { id, source }),
            None => Self::Missing,
        }
    }

    pub(crate) fn from_ids(ids: BTreeSet<String>, source: Source) -> Self {
        let mut ids = ids.into_iter();
        let Some(first) = ids.next() else {
            return Self::Missing;
        };
        if ids.next().is_some() {
            return Self::Ambiguous;
        }
        Self::Found(Conversation { id: first, source })
    }
}

/// Runs the searches in order, each only if the previous ones found nothing.
pub(crate) fn resolve(steps: &[&dyn Fn() -> Lookup]) -> Option<Conversation> {
    for step in steps {
        match step() {
            Lookup::Missing => {}
            Lookup::Found(conversation) => return Some(conversation),
            Lookup::Ambiguous => return None,
        }
    }
    None
}

/// The configuration folder when it is not the default one. A relative path, one with control
/// characters or a missing variable give `None`.
pub fn custom_config_dir(agent: &str, process: &AgentProcess) -> Option<PathBuf> {
    let config = crate::find(agent)?.config.as_ref()?;
    let raw = process.config_env.as_deref()?;
    if raw.is_empty() || raw.chars().any(char::is_control) {
        return None;
    }
    let path = Path::new(raw);
    if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return None;
    }
    let normalized = normalize(path)?;
    let default = normalize(&process.home.join(&config.home))?;
    (normalized != default).then_some(normalized)
}

fn normalize(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir | Component::Normal(_) => out.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

/// The folder the agent uses, or `None` when its variable has a value that cannot be used: the
/// default folder would be the one of other sessions.
pub(crate) fn agent_config_root(agent: &str, process: &AgentProcess) -> Option<PathBuf> {
    let default = process.home.join(&crate::find(agent)?.config.as_ref()?.home);
    let Some(raw) = process.config_env.as_deref() else {
        return Some(default);
    };
    custom_config_dir(agent, process).or_else(|| (normalize(Path::new(raw)) == normalize(&default)).then_some(default))
}

pub fn find_conversation(agent: &str, process: &AgentProcess) -> Option<Conversation> {
    match agent {
        "claude" => claude::find(process),
        "codex" => codex::find(process),
        "agy" => agy::find(process),
        "opencode" => opencode::find(process),
        _ => None,
    }
}

/// Claude's folder name for the conversations of a working directory.
pub fn claude_project_name(cwd: &Path) -> String {
    cwd.to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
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

pub fn match_flag_value(arg1: Option<&str>, arg2: Option<&str>, flags: &[&str]) -> Option<String> {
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

/// Extracts a conversation ID from an agent's `/proc/<pid>/cmdline` argv.
pub fn extract_from_cmdline(agent: &str, args: &[String]) -> Option<String> {
    for i in 0..args.len() {
        let a = args[i].as_str();
        let next = args.get(i + 1).map(String::as_str);
        let hit = match agent {
            "claude" => match_flag_value(Some(a), next, &["--resume", "-r", "--session-id"]),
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

pub(crate) fn arguments(agent: &str, process: &AgentProcess) -> Lookup {
    Lookup::from_option(extract_from_cmdline(agent, &process.args), Source::Arguments)
}

pub(crate) fn extract_from_fd_paths(agent: &str, config: &Path, targets: &[PathBuf]) -> Lookup {
    let mut ids = BTreeSet::new();
    for path in targets.iter().take(MAX_OPEN_FILES) {
        let id = match agent {
            "claude" => claude::id_from_open_file(config, path),
            "codex" => codex::id_from_open_file(config, path),
            "agy" => agy::id_from_open_file(config, path),
            _ => None,
        };
        if let Some(id) = id {
            ids.insert(id);
            if ids.len() > 1 {
                return Lookup::Ambiguous;
            }
        }
    }
    Lookup::from_ids(ids, Source::OpenFile)
}

pub(crate) fn looks_like_uuid(s: &str) -> Option<String> {
    if s.len() != 36 {
        return None;
    }
    for (i, b) in s.bytes().enumerate() {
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

pub(crate) fn extract_trailing_uuid(stem: &str) -> Option<String> {
    let start = stem.len().checked_sub(36)?;
    looks_like_uuid(stem.get(start..)?)
}

/// Opens a regular file; never follows a link nor waits on a FIFO.
fn open_regular(path: &Path) -> Option<File> {
    let file = File::options().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path).ok()?;
    file.metadata().ok()?.file_type().is_file().then_some(file)
}

pub(crate) fn read_capped(path: &Path, max: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    open_regular(path)?.take(max as u64 + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= max).then_some(bytes)
}

pub(crate) fn read_json_file<T: DeserializeOwned>(path: &Path, max: usize) -> Option<T> {
    let bytes = read_capped(path, max)?;
    serde_json::from_slice(&bytes).ok()
}

/// The JSON values of the first lines, up to `max` bytes in all; other lines are skipped.
pub(crate) fn json_lines(path: &Path, max: usize) -> impl Iterator<Item = serde_json::Value> {
    let reader = open_regular(path).map(|file| BufReader::new(file.take(max as u64)));
    reader.into_iter().flat_map(|reader| reader.split(b'\n').map_while(Result::ok)).filter_map(|line| serde_json::from_slice(&line).ok())
}

/// The `.jsonl` files of a folder changed since the agent started; `None` when the folder has too
/// many entries to know.
pub(crate) fn recent_records(dir: &Path, since_unix: u64) -> Option<Vec<PathBuf>> {
    let mut recent = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return Some(recent);
    };
    for (index, entry) in entries.flatten().enumerate() {
        if index >= MAX_FOLDER_ENTRIES {
            return None;
        }
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_file() && mtime_unix(&meta).is_some_and(|modified| modified >= min_mtime(since_unix)) {
            recent.push(path);
        }
    }
    Some(recent)
}

pub(crate) fn mtime_unix(meta: &fs::Metadata) -> Option<u64> {
    meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs())
}

pub fn modified_unix(path: &Path) -> Option<u64> {
    mtime_unix(&fs::symlink_metadata(path).ok()?)
}

pub(crate) fn min_mtime(since_unix: u64) -> u64 {
    since_unix.saturating_sub(MTIME_TOLERANCE)
}

pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            extract_from_fd_paths(
                "claude",
                Path::new("/home/u/.claude"),
                &[PathBuf::from("/home/u/.claude/projects/-home-u/60af962b-4435-4ca4-aaaf-c4bf7930978f.jsonl")]
            ),
            Lookup::Found(Conversation { id: "60af962b-4435-4ca4-aaaf-c4bf7930978f".into(), source: Source::OpenFile })
        );
        assert_eq!(
            extract_from_fd_paths(
                "agy",
                Path::new("/home/u/.gemini/antigravity-cli"),
                &[PathBuf::from(
                    "/home/u/.gemini/antigravity-cli/brain/ea76772b-dbb3-4faf-a83f-9ce3154b3c1d/transcript.jsonl"
                )]
            ),
            Lookup::Found(Conversation { id: "ea76772b-dbb3-4faf-a83f-9ce3154b3c1d".into(), source: Source::OpenFile })
        );
        assert_eq!(
            extract_from_fd_paths(
                "codex",
                Path::new("/home/u/.codex"),
                &[PathBuf::from(
                    "/home/u/.codex/sessions/2026/11/16/rollout-2026-11-16T08-53-19-01a1e434-5bb5-7de3-bae9-756fdfb7b8a7.jsonl"
                )]
            ),
            Lookup::Found(Conversation { id: "01a1e434-5bb5-7de3-bae9-756fdfb7b8a7".into(), source: Source::OpenFile })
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
    fn trailing_uuid_extraction_never_panics_on_unicode() {
        assert_eq!(extract_trailing_uuid(&"ñ".repeat(20)), None);
        assert_eq!(extract_trailing_uuid("rollout-2026-11-16T08-53-19-01a1e434-5bb5-7de3-bae9-756fdfb7b8a7"), Some("01a1e434-5bb5-7de3-bae9-756fdfb7b8a7".into()));
    }

    #[test]
    fn finds_recent_session_on_disk() {
        let root = std::env::temp_dir().join(format!("capy-agents-disk-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = fs::remove_dir_all(&root);
        let claude_dir = root.join(".claude/projects/-tmp-proj");
        fs::create_dir_all(&claude_dir).unwrap();
        let uuid = "60af962b-4435-4ca4-aaaf-c4bf7930978f";
        fs::write(claude_dir.join(format!("{uuid}.jsonl")), b"{}").unwrap();
        let process = AgentProcess {
            cwd: Some(PathBuf::from("/tmp/proj")),
            home: root.clone(),
            since_unix: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(),
            ..AgentProcess::default()
        };
        assert_eq!(
            find_conversation("claude", &process),
            Some(Conversation { id: uuid.into(), source: Source::Disk })
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
