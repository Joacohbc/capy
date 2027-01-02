//! The workspace on this machine: what the UI runs for local spaces and what
//! `capyd --workspace-stdio` runs on an SSH host. One implementation for both.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use capy_core::agent_files::{self, AgentFile};
use capy_core::exec::{self, ExecResult};
use capy_core::files::{self, TextFile, Version};
use capy_core::fs::{self, Listing};
use capy_core::gh::{self, PrInfo, PullRequest};
use capy_core::git::{
    self, Commit, CommitFile, CommitMode, CompareSummary, Diff, DiffTarget, FileAction, Hunk, HunkAction, Stash, StashAction, StashMode, Status, Worktree,
};
use capy_core::index::{FileIndex, Results as IndexResults};
use capy_core::space_state::{SaveOutcome, SpaceStore, StoredSpace};
use capy_core::state::{state_dir, write_atomic};
use capy_core::sysinfo::{Port, Sampler, Snapshot};

use crate::ops::{Exported, Workspace};
use crate::{RpcReadError, RpcWriteOutcome, MAX_BINARY_BYTES, MAX_NOTE_ARCHIVE_BYTES};

pub const PROMPT_ROOT: &str = "/tmp/capy-prompts";
const MAX_PROMPT_EXPORTS: usize = 20;
const PROMPT_MAX_AGE_SECS: u64 = 24 * 60 * 60;
const MAX_SLUG: usize = 48;

pub struct LocalWorkspace {
    index: Arc<FileIndex>,
    sampler: Mutex<Sampler>,
    exec_timeout: Duration,
    spaces: SpaceStore,
}

impl LocalWorkspace {
    /// `exec_timeout` bounds plugin commands: shorter on a remote worker, where the reply must
    /// beat the client's RPC timeout.
    pub fn new(exec_timeout: Duration) -> Self {
        Self::with_spaces_dir(exec_timeout, state_dir().join("spaces"))
    }

    pub fn with_spaces_dir(exec_timeout: Duration, spaces: PathBuf) -> Self {
        Self {
            index: Arc::new(FileIndex::default()),
            sampler: Mutex::new(Sampler::default()),
            exec_timeout,
            spaces: SpaceStore::new(spaces),
        }
    }

    /// Like [`Workspace::export_prompt`], but `write_assets` puts files into the assets folder
    /// itself, so local notes can copy large media instead of loading it in memory.
    pub fn export_prompt_with(&self, slug: &str, markdown: &str, write_assets: impl FnOnce(&Path) -> Result<(), String>) -> Result<Exported, String> {
        export_prompt_in(Path::new(PROMPT_ROOT), slug, markdown, true, write_assets)
    }
}

/// Writes `<root>/<slug>-<time>/prompt.md` (and its assets) readable only by this user. `root`
/// lives in a shared `/tmp`: it must be a real folder owned by this user and closed to others,
/// or nothing is written (another user could read the prompt or swap a symlink in).
/// `{{ASSETS}}/` becomes the assets folder only with `rewrite_assets`, so a patch quoting the
/// placeholder is not changed.
pub fn export_prompt_in(root: &Path, slug: &str, markdown: &str, rewrite_assets: bool, write_assets: impl FnOnce(&Path) -> Result<(), String>) -> Result<Exported, String> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
    let slug: String = slug.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(MAX_SLUG).collect();
    match std::fs::DirBuilder::new().mode(0o700).create(root) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.to_string()),
    }
    let meta = std::fs::symlink_metadata(root).map_err(|e| e.to_string())?;
    // SAFETY: getuid has no preconditions and cannot fail.
    let uid = unsafe { libc::getuid() };
    if !meta.file_type().is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
        return Err(format!("{} no es una carpeta privada de este usuario: no se escribe el prompt", root.display()));
    }
    prune_prompts(root);
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let base = format!("{}-{secs}", if slug.is_empty() { "note" } else { &slug });
    let dir = (0..100)
        .map(|n| root.join(if n == 0 { base.clone() } else { format!("{base}-{n}") }))
        .find(|d| std::fs::DirBuilder::new().mode(0o700).create(d).is_ok())
        .ok_or("no se pudo crear la carpeta del prompt")?;
    let assets = dir.join("assets");
    std::fs::DirBuilder::new().mode(0o700).create(&assets).map_err(|e| e.to_string())?;
    write_assets(&assets)?;
    let markdown = if rewrite_assets { markdown.replace("{{ASSETS}}/", &format!("{}/", assets.display())) } else { markdown.to_owned() };
    let md_path = dir.join("prompt.md");
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(&md_path).map_err(|e| e.to_string())?;
    file.write_all(markdown.as_bytes()).map_err(|e| e.to_string())?;
    Ok(Exported { dir: dir.to_string_lossy().into_owned(), md_path: md_path.to_string_lossy().into_owned(), markdown })
}

/// A name usable as one path component (no separators, `.`/`..` or NUL).
pub fn is_plain_name(name: &str) -> bool {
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

fn path_string(p: PathBuf) -> String {
    p.to_string_lossy().into_owned()
}

impl Workspace for LocalWorkspace {
    fn fs_list(&self, path: String) -> Result<Listing, String> {
        fs::list_dir(Path::new(&path)).map_err(|e| e.to_string())
    }

    fn fs_create(&self, parent: String, relative: String, dir: bool) -> Result<String, String> {
        fs::create(Path::new(&parent), &relative, dir).map(path_string)
    }

    fn fs_rename(&self, path: String, new_name: String) -> Result<String, String> {
        fs::rename(Path::new(&path), &new_name).map(path_string)
    }

    fn fs_trash(&self, path: String) -> Result<(), String> {
        fs::trash(Path::new(&path))
    }

    fn file_read(&self, path: String) -> Result<Result<TextFile, RpcReadError>, String> {
        Ok(files::read_text(Path::new(&path)).map_err(RpcReadError::from))
    }

    fn file_write(&self, path: String, text: String, expected: Option<Version>, force: bool) -> Result<RpcWriteOutcome, String> {
        files::write_text(Path::new(&path), &text, expected, force).map(RpcWriteOutcome::from).map_err(|e| e.to_string())
    }

    fn file_version(&self, path: String) -> Result<Option<Version>, String> {
        Ok(files::current_version(Path::new(&path)))
    }

    fn file_bytes(&self, path: String) -> Result<Vec<u8>, String> {
        read_up_to(&path, MAX_BINARY_BYTES)
    }

    fn note_file_bytes(&self, path: String) -> Result<Vec<u8>, String> {
        read_up_to(&path, MAX_NOTE_ARCHIVE_BYTES as u64)
    }

    fn write_bytes_atomic(&self, path: String, bytes: Vec<u8>) -> Result<(), String> {
        if bytes.len() > MAX_NOTE_ARCHIVE_BYTES {
            return Err("archivo demasiado grande".into());
        }
        let p = Path::new(&path);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        write_atomic(p, &bytes).map_err(|e| e.to_string())
    }

    fn index_search(&self, root: String, query: String) -> Result<IndexResults, String> {
        Ok(self.index.search(Path::new(&root), &query))
    }

    fn index_invalidate(&self) -> Result<(), String> {
        self.index.invalidate();
        Ok(())
    }

    fn git_status(&self, dir: String) -> Result<Option<Status>, String> {
        git::status(Path::new(&dir))
    }

    fn git_discover(&self, dir: String, max_depth: u32) -> Result<Vec<String>, String> {
        git::discover_repos(Path::new(&dir), max_depth)
    }

    fn git_worktrees(&self, root: String) -> Result<Vec<Worktree>, String> {
        git::worktrees(Path::new(&root))
    }

    fn git_diff(&self, root: String, path: String, orig: Option<String>, staged: bool) -> Result<Diff, String> {
        git::diff(Path::new(&root), &path, orig.as_deref(), staged)
    }

    fn git_hunk(&self, root: String, path: String, hunk: Hunk, action: HunkAction) -> Result<(), String> {
        git::apply_hunk(Path::new(&root), &path, hunk, action)
    }

    fn git_files(&self, root: String, paths: Vec<String>, action: FileAction) -> Result<(), String> {
        git::apply_files(Path::new(&root), &paths, action)
    }

    fn git_commit(&self, root: String, message: String, mode: CommitMode) -> Result<String, String> {
        git::commit(Path::new(&root), &message, mode)
    }

    fn git_head_pushed(&self, root: String) -> Result<bool, String> {
        Ok(git::head_pushed(Path::new(&root)))
    }

    fn git_last_message(&self, root: String) -> Result<Option<String>, String> {
        Ok(git::last_message(Path::new(&root)))
    }

    fn git_push(&self, root: String) -> Result<String, String> {
        git::push(Path::new(&root))
    }

    fn git_pull(&self, root: String) -> Result<String, String> {
        git::pull(Path::new(&root))
    }

    fn git_commit_diff(&self, root: String, commit: String, path: String, orig: Option<String>) -> Result<Diff, String> {
        git::commit_diff(Path::new(&root), &commit, &path, orig.as_deref())
    }

    fn git_stash_list(&self, root: String) -> Result<Vec<Stash>, String> {
        git::stash_list(Path::new(&root))
    }

    fn git_stash_push(&self, root: String, mode: StashMode, message: String) -> Result<(), String> {
        git::stash_push(Path::new(&root), mode, &message)
    }

    fn git_stash_action(&self, root: String, index: u32, action: StashAction) -> Result<(), String> {
        git::stash_action(Path::new(&root), index, action)
    }

    fn git_stash_clear(&self, root: String) -> Result<(), String> {
        git::stash_clear(Path::new(&root))
    }

    fn git_log(&self, root: String, branch: String, query: String, skip: u32) -> Result<Vec<Commit>, String> {
        git::log(Path::new(&root), &branch, &query, skip)
    }

    fn git_branches(&self, root: String) -> Result<Vec<String>, String> {
        git::branches(Path::new(&root))
    }

    fn git_refs(&self, root: String) -> Result<Vec<String>, String> {
        git::refs(Path::new(&root))
    }

    fn git_commit_files(&self, root: String, commit: String) -> Result<Vec<CommitFile>, String> {
        git::commit_files(Path::new(&root), &commit)
    }

    fn git_compare_files(&self, root: String, base: String, head: String, three_dot: bool) -> Result<CompareSummary, String> {
        git::compare_files(Path::new(&root), &base, &head, three_dot)
    }

    fn git_compare_diff(
        &self,
        root: String,
        base: String,
        head: String,
        path: String,
        orig: Option<String>,
        three_dot: bool,
    ) -> Result<Diff, String> {
        git::compare_diff(Path::new(&root), &base, &head, &path, orig.as_deref(), three_dot)
    }

    fn git_compare_diff_batch(
        &self,
        root: String,
        base: String,
        head: String,
        files: Vec<DiffTarget>,
        three_dot: bool,
    ) -> Result<Vec<Diff>, String> {
        git::compare_diff_batch(Path::new(&root), &base, &head, &files, three_dot)
    }

    fn gh_available(&self) -> Result<bool, String> {
        Ok(gh::available())
    }

    fn gh_prs(&self, root: String, state: String, query: String) -> Result<Option<Vec<PullRequest>>, String> {
        gh::prs(Path::new(&root), &state, &query)
    }

    fn gh_pr_checkout(&self, root: String, number: u32) -> Result<(), String> {
        gh::checkout(Path::new(&root), number)
    }

    fn gh_pr_info(&self, root: String, number: u32) -> Result<PrInfo, String> {
        gh::pr_info(Path::new(&root), number)
    }

    fn gh_pr_fetch(&self, root: String, number: u32, url: String, base_oid: String, head_oid: String) -> Result<(), String> {
        gh::ensure_pr_commits(Path::new(&root), number, &url, &base_oid, &head_oid)
    }

    fn export_prompt(&self, slug: String, markdown: String, assets: Vec<(String, Vec<u8>)>) -> Result<Exported, String> {
        export_prompt_in(Path::new(PROMPT_ROOT), &slug, &markdown, !assets.is_empty(), |dir| {
            for (name, bytes) in &assets {
                if is_plain_name(name) {
                    std::fs::write(dir.join(name), bytes).map_err(|e| format!("no se puede escribir {name}: {e}"))?;
                }
            }
            Ok(())
        })
    }

    fn sys_snapshot(&self) -> Result<Snapshot, String> {
        Ok(self.sampler.lock().unwrap_or_else(|e| e.into_inner()).sample())
    }

    fn sys_ports(&self) -> Result<Vec<Port>, String> {
        Ok(self.sampler.lock().unwrap_or_else(|e| e.into_inner()).ports())
    }

    fn handoff_summary(&self, cwd: String) -> Result<capy_core::handoff::Summary, String> {
        capy_core::handoff::summarize(Path::new(&cwd))
    }

    fn space_state_list(&self) -> Result<Vec<StoredSpace>, String> {
        self.spaces.list()
    }

    fn space_state_load(&self, id: String) -> Result<Option<StoredSpace>, String> {
        self.spaces.load(&id)
    }

    fn space_state_save(&self, id: String, base_rev: u64, json: String) -> Result<SaveOutcome, String> {
        self.spaces.save(&id, base_rev, json)
    }

    fn space_state_delete(&self, id: String) -> Result<(), String> {
        self.spaces.delete(&id)
    }

    fn exec(&self, argv: Vec<String>, cwd: Option<String>) -> Result<ExecResult, String> {
        exec::run(&argv, cwd.as_deref(), self.exec_timeout)
    }

    fn programs_installed(&self, names: Vec<String>) -> Result<Vec<String>, String> {
        Ok(exec::installed(&names))
    }

    fn agent_files(&self, root: String) -> Result<Vec<AgentFile>, String> {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        Ok(agent_files::list(Path::new(&root), &home))
    }
}

/// A regular file of at most `max` bytes. A device may never end, and a file of `/proc` says that it
/// is regular and empty but has gigabytes, so what counts is what is read.
fn read_up_to(path: &str, max: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    // Asked before opening it too: opening a pipe waits for its other end.
    if !std::fs::metadata(path).map_err(|e| e.to_string())?.is_file() {
        return Err("no es un archivo regular".into());
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    let too_large = |size: u64| format!("archivo demasiado grande ({} MB)", size / 1024 / 1024);
    if size > max {
        return Err(too_large(size));
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(max + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err(too_large(max));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    #[test]
    fn prompts_are_refused_in_a_folder_other_users_can_reach() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("capy-prompts-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(super::export_prompt_in(&root, "x", "hi", false, |_| Ok(())).is_err(), "a world-writable root is someone else's trap");
        let link = std::env::temp_dir().join(format!("capy-prompts-link-{}", std::process::id()));
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&root, &link).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(super::export_prompt_in(&link, "x", "hi", false, |_| Ok(())).is_err(), "a symlinked root is refused");
        let _ = std::fs::remove_file(&link);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn prompts_are_private_and_never_overwrite_or_follow_what_is_there() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("capy-prompts-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let a = super::export_prompt_in(&root, "h", "uno {{ASSETS}}/x", false, |_| Ok(())).unwrap();
        let b = super::export_prompt_in(&root, "h", "dos", false, |_| Ok(())).unwrap();
        assert_ne!(a.dir, b.dir, "same second: a new folder, never the same file");
        assert_eq!(std::fs::read_to_string(&a.md_path).unwrap(), "uno {{ASSETS}}/x", "no rewrite without assets");
        assert_eq!(std::fs::metadata(&a.md_path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(&a.dir).unwrap().permissions().mode() & 0o777, 0o700);
        let _ = std::fs::remove_dir_all(&root);
    }

    use super::*;

    #[test]
    fn note_file_bytes_accepts_files_above_the_viewer_binary_cap() {
        let dir = std::env::temp_dir().join(format!("capy-rpc-note-cap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("big.bin");
        let handle = std::fs::File::create(&file).unwrap();
        handle.set_len(super::MAX_BINARY_BYTES + 1).unwrap();
        drop(handle);
        let ws = LocalWorkspace::new(Duration::from_secs(5));
        let path = file.to_string_lossy().into_owned();
        assert!(ws.file_bytes(path.clone()).unwrap_err().contains("demasiado grande"));
        assert!(ws.file_bytes("/dev/zero".into()).unwrap_err().contains("regular"), "it never ends");
        #[cfg(target_os = "linux")]
        assert!(read_up_to("/proc/self/maps", 100).unwrap_err().contains("grande"), "it says that it is empty");
        let bytes = ws.note_file_bytes(path).unwrap();
        assert_eq!(bytes.len() as u64, super::MAX_BINARY_BYTES + 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn space_state_ops_round_trip_over_the_wire_format() {
        use crate::ops::{Call, Reply};
        let dir = std::env::temp_dir().join(format!("capy-rpc-spaces-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ws = LocalWorkspace::with_spaces_dir(Duration::from_secs(5), dir.clone());
        let wire = |call: Call| -> Reply {
            let call: Call = postcard::from_bytes(&postcard::to_stdvec(&call).unwrap()).unwrap();
            let reply = call.run(&ws).unwrap();
            postcard::from_bytes(&postcard::to_stdvec(&reply).unwrap()).unwrap()
        };
        let saved = wire(Call::SpaceStateSave { id: "w-1".into(), base_rev: 0, json: r#"{"tabs":[]}"#.into() });
        assert!(matches!(saved, Reply::SpaceStateSave(SaveOutcome::Saved { rev: 1 })));
        let stale = wire(Call::SpaceStateSave { id: "w-1".into(), base_rev: 0, json: "{}".into() });
        assert!(matches!(stale, Reply::SpaceStateSave(SaveOutcome::Conflict { current }) if current.rev == 1));
        assert!(matches!(wire(Call::SpaceStateLoad { id: "w-1".into() }), Reply::SpaceStateLoad(Some(s)) if s.json == r#"{"tabs":[]}"#));
        assert!(matches!(wire(Call::SpaceStateList {}), Reply::SpaceStateList(list) if list.len() == 1));
        assert!(matches!(wire(Call::SpaceStateDelete { id: "w-1".into() }), Reply::SpaceStateDelete(())));
        assert!(matches!(wire(Call::SpaceStateLoad { id: "w-1".into() }), Reply::SpaceStateLoad(Some(s)) if s.deleted && s.rev == 2));
        assert!(matches!(wire(Call::SpaceStateList {}), Reply::SpaceStateList(list) if list.is_empty()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn exported_prompts_keep_assets_inside_their_folder() {
        let ws = LocalWorkspace::new(Duration::from_secs(5));
        let out = ws
            .export_prompt(
                "my note!/../x".into(),
                "see {{ASSETS}}/a.png".into(),
                vec![("a.png".into(), vec![1, 2]), ("../evil".into(), vec![3])],
            )
            .unwrap();
        let dir = PathBuf::from(&out.dir);
        assert!(dir.file_name().unwrap().to_string_lossy().starts_with("mynotex-"));
        assert_eq!(std::fs::read(dir.join("assets/a.png")).unwrap(), vec![1, 2]);
        assert!(!dir.join("evil").exists() && !dir.parent().unwrap().join("evil").exists());
        assert!(out.markdown.contains(&format!("{}/assets/a.png", out.dir)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn agent_files_answers_with_a_skill_of_root_and_wire_version_is_thirteen() {
        let dir = std::env::temp_dir().join(format!("capy-rpc-agent-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("space");
        let skill = root.join(".agents/skills/from-space/SKILL.md");
        std::fs::create_dir_all(skill.parent().unwrap()).unwrap();
        std::fs::write(
            &skill,
            "---\nname: from-space\ndescription: root skill\n---\n",
        )
        .unwrap();
        let ws = LocalWorkspace::with_spaces_dir(Duration::from_secs(5), dir.join("spaces"));
        let files = ws.agent_files(root.to_string_lossy().into_owned()).unwrap();
        let found = files
            .iter()
            .find(|f| f.name == "from-space" && f.scope == capy_core::agent_files::Scope::Space)
            .expect("skill of root is listed");
        assert_eq!(found.kind, capy_core::agent_files::Kind::Skill);
        assert_eq!(found.description, "root skill");
        assert_eq!(crate::WORKSPACE_RPC_VERSION, 13);
        let _ = std::fs::remove_dir_all(dir);
    }
}
