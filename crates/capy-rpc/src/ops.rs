//! Workspace operations, declared once.
//!
//! `workspace_ops!` turns the list below into:
//! - [`Call`]: the operation and its typed arguments, sent over the wire with `postcard`;
//! - [`Reply`]: its typed result (one variant per operation, so a mismatch is caught);
//! - [`Workspace`]: the trait the UI codes against, implemented by
//!   [`crate::local::LocalWorkspace`] (this machine, also what the remote worker runs) and by
//!   [`RemoteWorkspace`] (one round trip to `capyd --workspace-stdio`).
//!
//! Adding an operation is one line here plus its body in `LocalWorkspace`: the remote side, the
//! wire format and the worker's dispatch follow from it.

use std::sync::Arc;

use capy_core::agent_files::AgentFile;
use capy_core::exec::ExecResult;
use capy_core::files::{TextFile, Version};
use capy_core::fs::Listing;
use capy_core::gh::{PrInfo, PullRequest};
use capy_core::handoff::Summary as HandoffSummary;
use capy_core::git::{
    Commit, CommitFile, CommitMode, CompareSummary, Diff, DiffTarget, FileAction, Hunk, HunkAction, Stash, StashAction, StashMode, Status, Worktree,
};
use capy_core::index::Results as IndexResults;
use capy_core::space_state::{SaveOutcome, StoredSpace};
use capy_core::sysinfo::{Port, Snapshot};
use serde::{Deserialize, Serialize};

use crate::client::RpcClient;
use crate::{RpcReadError, RpcWriteOutcome};

/// Prompt exported from a note for an agent to read (`/tmp/capy-prompts/<slug>-<time>/`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    pub dir: String,
    pub md_path: String,
    pub markdown: String,
}

macro_rules! workspace_ops {
    ($( $(#[doc = $doc:literal])* $variant:ident => fn $name:ident($($arg:ident: $ty:ty),* $(,)?) -> $out:ty; )*) => {
        /// One workspace operation with its arguments.
        #[derive(Clone, Debug, Serialize, Deserialize)]
        pub enum Call {
            $( $variant { $($arg: $ty),* }, )*
        }

        /// The typed result of a [`Call`], same variant name.
        #[derive(Clone, Debug, Serialize, Deserialize)]
        pub enum Reply {
            $( $variant($out), )*
        }

        /// Everything the UI can do in a space, wherever the space lives.
        pub trait Workspace: Send + Sync {
            $( $(#[doc = $doc])* fn $name(&self, $($arg: $ty),*) -> Result<$out, String>; )*
        }

        impl Call {
            pub fn name(&self) -> &'static str {
                match self {
                    $( Call::$variant { .. } => stringify!($name), )*
                }
            }

            /// Runs this call on `ws` and wraps the result in the matching [`Reply`].
            pub fn run(self, ws: &dyn Workspace) -> Result<Reply, String> {
                match self {
                    $( Call::$variant { $($arg),* } => ws.$name($($arg),*).map(Reply::$variant), )*
                }
            }
        }

        impl Reply {
            /// The result alone, as the WebView receives it from a command.
            pub fn to_json(&self) -> serde_json::Value {
                match self {
                    $( Reply::$variant(value) => serde_json::to_value(value).unwrap_or(serde_json::Value::Null), )*
                }
            }
        }

        impl Workspace for RemoteWorkspace {
            $(
                fn $name(&self, $($arg: $ty),*) -> Result<$out, String> {
                    match self.0.call(Call::$variant { $($arg),* })? {
                        Reply::$variant(value) => Ok(value),
                        #[allow(unreachable_patterns)]
                        other => Err(unexpected(stringify!($name), &other)),
                    }
                }
            )*
        }
    };
}

/// A workspace on an SSH host, reached through its RPC client.
pub struct RemoteWorkspace(pub Arc<RpcClient>);

fn unexpected(op: &str, reply: &Reply) -> String {
    format!("respuesta inesperada del servidor remoto a {op}: {reply:?}")
}

workspace_ops! {
    // Explorer
    FsList => fn fs_list(path: String) -> Listing;
    FsCreate => fn fs_create(parent: String, relative: String, dir: bool) -> String;
    FsRename => fn fs_rename(path: String, new_name: String) -> String;
    /// Moves to the trash, never deletes.
    FsTrash => fn fs_trash(path: String) -> ();

    // Editor and viewers
    FileRead => fn file_read(path: String) -> Result<TextFile, RpcReadError>;
    /// Writes only if the file is still at `expected` (unless `force`), atomically.
    FileWrite => fn file_write(path: String, text: String, expected: Option<Version>, force: bool) -> RpcWriteOutcome;
    FileVersion => fn file_version(path: String) -> Option<Version>;
    /// Raw bytes for viewers, capped at `MAX_BINARY_BYTES`.
    FileBytes => fn file_bytes(path: String) -> Vec<u8>;
    /// Note archives and picked media, served with the note archive cap instead of the viewer cap.
    NoteFileBytes => fn note_file_bytes(path: String) -> Vec<u8>;
    WriteBytesAtomic => fn write_bytes_atomic(path: String, bytes: Vec<u8>) -> ();
    IndexSearch => fn index_search(root: String, query: String) -> IndexResults;
    IndexInvalidate => fn index_invalidate() -> ();

    // Git
    GitStatus => fn git_status(dir: String) -> Option<Status>;
    GitDiscover => fn git_discover(dir: String, max_depth: u32) -> Vec<String>;
    GitWorktrees => fn git_worktrees(root: String) -> Vec<Worktree>;
    GitDiff => fn git_diff(root: String, path: String, orig: Option<String>, staged: bool) -> Diff;
    GitHunk => fn git_hunk(root: String, path: String, hunk: Hunk, action: HunkAction) -> ();
    GitFiles => fn git_files(root: String, paths: Vec<String>, action: FileAction) -> ();
    GitCommit => fn git_commit(root: String, message: String, mode: CommitMode) -> String;
    GitHeadPushed => fn git_head_pushed(root: String) -> bool;
    GitLastMessage => fn git_last_message(root: String) -> Option<String>;
    GitPush => fn git_push(root: String) -> String;
    GitPull => fn git_pull(root: String) -> String;
    GitCommitDiff => fn git_commit_diff(root: String, commit: String, path: String, orig: Option<String>) -> Diff;
    GitStashList => fn git_stash_list(root: String) -> Vec<Stash>;
    GitStashPush => fn git_stash_push(root: String, mode: StashMode, message: String) -> ();
    GitStashAction => fn git_stash_action(root: String, index: u32, action: StashAction) -> ();
    GitStashClear => fn git_stash_clear(root: String) -> ();
    GitLog => fn git_log(root: String, branch: String, query: String, skip: u32) -> Vec<Commit>;
    GitBranches => fn git_branches(root: String) -> Vec<String>;
    GitRefs => fn git_refs(root: String) -> Vec<String>;
    GitCommitFiles => fn git_commit_files(root: String, commit: String) -> Vec<CommitFile>;
    GitCompareFiles => fn git_compare_files(root: String, base: String, head: String, three_dot: bool) -> CompareSummary;
    GitCompareDiff => fn git_compare_diff(root: String, base: String, head: String, path: String, orig: Option<String>, three_dot: bool) -> Diff;
    GitCompareDiffBatch => fn git_compare_diff_batch(root: String, base: String, head: String, files: Vec<DiffTarget>, three_dot: bool) -> Vec<Diff>;
    GhAvailable => fn gh_available() -> bool;
    /// `None` when `gh` is not installed.
    GhPrs => fn gh_prs(root: String, state: String, query: String) -> Option<Vec<PullRequest>>;
    GhPrCheckout => fn gh_pr_checkout(root: String, number: u32) -> ();
    /// Brings a PR's base and head commits into the local object store (`git fetch`, no refs);
    /// its files and diffs then come from `GitCompare*` on those commits.
    /// Author, first/last commit and CI checks of a pull request (`gh pr view`).
    GhPrInfo => fn gh_pr_info(root: String, number: u32) -> PrInfo;
    GhPrFetch => fn gh_pr_fetch(root: String, number: u32, url: String, base_oid: String, head_oid: String) -> ();

    // Notes
    /// Writes a prompt (and its assets, `(name, bytes)`) where agents on this machine can read it.
    ExportPrompt => fn export_prompt(slug: String, markdown: String, assets: Vec<(String, Vec<u8>)>) -> Exported;

    // Spaces: the layout of each Space, kept on the machine it runs on (D41)
    SpaceStateList => fn space_state_list() -> Vec<StoredSpace>;
    SpaceStateLoad => fn space_state_load(id: String) -> Option<StoredSpace>;
    /// Refused with the current copy when `base_rev` is not the stored revision (0 = new).
    SpaceStateSave => fn space_state_save(id: String, base_rev: u64, json: String) -> SaveOutcome;
    SpaceStateDelete => fn space_state_delete(id: String) -> ();

    // Handoff: what an agent's work in `cwd` leaves on this machine before it resumes in another Space (D44)
    /// Branch, uncommitted files and commits on no remote.
    HandoffSummary => fn handoff_summary(cwd: String) -> HandoffSummary;

    // Sidebar plugins
    SysSnapshot => fn sys_snapshot() -> Snapshot;
    SysPorts => fn sys_ports() -> Vec<Port>;
    /// Runs `argv` without a shell (see `capy_core::exec`).
    Exec => fn exec(argv: Vec<String>, cwd: Option<String>) -> ExecResult;

    // New-tab menu: which agent programs exist on this machine
    /// The bare program names found on PATH or in user-level install folders (`capy_core::exec::installed`).
    ProgramsInstalled => fn programs_installed(names: Vec<String>) -> Vec<String>;

    // Skills and subagents visible from a Space and from the user's home
    AgentFiles => fn agent_files(root: String) -> Vec<AgentFile>;
}
