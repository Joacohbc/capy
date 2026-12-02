//! Stateless workspace RPC protocol (`capyd --workspace-stdio`): filesystem, versioned editor
//! I/O, fuzzy file index, streaming search, git/gh, remote note I/O and system/plugin execution
//! over length-prefixed `postcard` frames.
//!
//! Kept separate from `capy-proto` so evolving workspace features never bumps `PROTOCOL_VERSION`
//! or restarts the persistent PTY daemon `capyd`.

pub mod client;
pub mod server;

use std::io::{self, Read, Write};

use capy_core::files::{ReadError, TextFile, Version, WriteOutcome};
use capy_core::fs::Listing;
use capy_core::index::Results as IndexResults;
use capy_core::search::{FileMatches, Options as SearchOptions, Summary as SearchSummary};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Bump on any wire change, and also when the worker's behavior must reach servers that already
/// have a `capyd` installed: the probe reinstalls only on a version mismatch.
/// v3: plugin `exec` children die with the worker (`PR_SET_PDEATHSIG`).
pub const WORKSPACE_RPC_VERSION: u32 = 3;
pub const MAX_RPC_BYTES: usize = 260 * 1024 * 1024;
pub const MAX_BINARY_BYTES: u64 = 100 * 1024 * 1024;
pub const MAX_NOTE_ARCHIVE_BYTES: usize = 250 * 1024 * 1024;

pub type RpcId = u64;

/// Plain enum mirror of `capy_core::files::ReadError` (postcard does not support internally tagged enums).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RpcReadError {
    NotFound,
    TooLarge { size: u64 },
    Binary,
    Io { message: String },
}

impl From<ReadError> for RpcReadError {
    fn from(e: ReadError) -> Self {
        match e {
            ReadError::NotFound => Self::NotFound,
            ReadError::TooLarge { size } => Self::TooLarge { size },
            ReadError::Binary => Self::Binary,
            ReadError::Io { message } => Self::Io { message },
        }
    }
}

impl From<RpcReadError> for ReadError {
    fn from(e: RpcReadError) -> Self {
        match e {
            RpcReadError::NotFound => Self::NotFound,
            RpcReadError::TooLarge { size } => Self::TooLarge { size },
            RpcReadError::Binary => Self::Binary,
            RpcReadError::Io { message } => Self::Io { message },
        }
    }
}

/// Plain enum mirror of `capy_core::files::WriteOutcome` for `postcard`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RpcWriteOutcome {
    Saved { version: Version },
    Conflict { current: Option<Version> },
}

impl From<WriteOutcome> for RpcWriteOutcome {
    fn from(o: WriteOutcome) -> Self {
        match o {
            WriteOutcome::Saved { version } => Self::Saved { version },
            WriteOutcome::Conflict { current } => Self::Conflict { current },
        }
    }
}

impl From<RpcWriteOutcome> for WriteOutcome {
    fn from(o: RpcWriteOutcome) -> Self {
        match o {
            RpcWriteOutcome::Saved { version } => Self::Saved { version },
            RpcWriteOutcome::Conflict { current } => Self::Conflict { current },
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum RpcRequest {
    Hello { version: u32 },
    // Filesystem & editor
    FsList { req: RpcId, path: String },
    FsCreate { req: RpcId, parent: String, relative: String, dir: bool },
    FsRename { req: RpcId, path: String, new_name: String },
    FsTrash { req: RpcId, path: String },
    FsWatch { dirs: Vec<String> },
    FileRead { req: RpcId, path: String },
    FileWrite { req: RpcId, path: String, text: String, expected: Option<Version>, force: bool },
    FileVersion { req: RpcId, path: String },
    FileWatch { paths: Vec<String> },
    FileBytes { req: RpcId, path: String },
    WriteBytesAtomic { req: RpcId, path: String, bytes: Vec<u8> },
    IndexSearch { req: RpcId, root: String, query: String },
    IndexInvalidate,
    SearchStart { id: u64, root: String, query: String, options: SearchOptions },
    SearchCancel,
    // Git & GitHub CLI
    GitStatus { req: RpcId, dir: String },
    GitWatch { root: Option<String> },
    GitDiff { req: RpcId, root: String, path: String, orig: Option<String>, staged: bool },
    GitHunk { req: RpcId, root: String, path: String, hunk_json: String, action_json: String },
    GitFiles { req: RpcId, root: String, paths: Vec<String>, action: String },
    GitCommit { req: RpcId, root: String, message: String, mode_json: String },
    GitHeadPushed { req: RpcId, root: String },
    GitLastMessage { req: RpcId, root: String },
    GitPush { req: RpcId, root: String },
    GitPull { req: RpcId, root: String },
    GitCommitDiff { req: RpcId, root: String, commit: String, path: String, orig: Option<String> },
    GitStashList { req: RpcId, root: String },
    GitStashPush { req: RpcId, root: String, mode_json: String, message: String },
    GitStashAction { req: RpcId, root: String, index: u32, action_json: String },
    GitStashClear { req: RpcId, root: String },
    GitLog { req: RpcId, root: String, branch: String, query: String, skip: u32 },
    GitBranches { req: RpcId, root: String },
    GitCommitFiles { req: RpcId, root: String, commit: String },
    GhAvailable { req: RpcId },
    GhPrs { req: RpcId, root: String, state: String, query: String },
    GhPrCheckout { req: RpcId, root: String, number: u32 },
    // Remote note prompt export
    ExportPrompt { req: RpcId, slug: String, markdown: String, assets: Vec<(String, Vec<u8>)> },
    // Sidebar plugins (system, ports, exec)
    SysSnapshot { req: RpcId },
    SysPorts { req: RpcId },
    Exec { req: RpcId, argv: Vec<String>, cwd: Option<String> },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum RpcResponse {
    Welcome { version: u32 },
    FsListing { req: RpcId, listing: Listing },
    Path { req: RpcId, path: String },
    Unit { req: RpcId },
    Bool { req: RpcId, value: bool },
    Text { req: RpcId, text: String },
    OptText { req: RpcId, text: Option<String> },
    Strings { req: RpcId, items: Vec<String> },
    Json { req: RpcId, json: String },
    FileReadOk { req: RpcId, file: TextFile },
    FileReadErr { req: RpcId, error: RpcReadError },
    FileWrite { req: RpcId, outcome: RpcWriteOutcome },
    FileVersion { req: RpcId, version: Option<Version> },
    FileBytes { req: RpcId, bytes: Vec<u8> },
    IndexResults { req: RpcId, results: IndexResults },
    Error { req: Option<RpcId>, message: String },
    FsChanged { dir: String },
    FileChanged { path: String },
    GitChanged,
    SearchFile { id: u64, file: FileMatches },
    SearchDone { id: u64, summary: SearchSummary },
    SearchError { id: u64, message: String },
}

pub fn write_msg<W: Write, T: Serialize>(w: &mut W, msg: &T) -> io::Result<()> {
    let payload = postcard::to_stdvec(msg).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if payload.len() > MAX_RPC_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("rpc message too large: {} bytes", payload.len())));
    }
    let mut buf = Vec::with_capacity(4 + payload.len());
    buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    buf.extend_from_slice(&payload);
    w.write_all(&buf)?;
    w.flush()
}

pub fn read_msg<R: Read, T: DeserializeOwned>(r: &mut R) -> io::Result<T> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_RPC_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("rpc message too large: {len} bytes")));
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)?;
    postcard::from_bytes(&payload).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn request_id(msg: &RpcResponse) -> Option<RpcId> {
    match msg {
        RpcResponse::FsListing { req, .. }
        | RpcResponse::Path { req, .. }
        | RpcResponse::Unit { req }
        | RpcResponse::Bool { req, .. }
        | RpcResponse::Text { req, .. }
        | RpcResponse::OptText { req, .. }
        | RpcResponse::Strings { req, .. }
        | RpcResponse::Json { req, .. }
        | RpcResponse::FileReadOk { req, .. }
        | RpcResponse::FileReadErr { req, .. }
        | RpcResponse::FileWrite { req, .. }
        | RpcResponse::FileVersion { req, .. }
        | RpcResponse::FileBytes { req, .. }
        | RpcResponse::IndexResults { req, .. } => Some(*req),
        RpcResponse::Error { req, .. } => *req,
        _ => None,
    }
}
