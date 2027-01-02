//! Stateless workspace RPC protocol (`capyd --workspace-stdio`): filesystem, versioned editor
//! I/O, fuzzy file index, streaming search, git/gh, remote note I/O and system/plugin execution
//! over length-prefixed `postcard` frames.
//!
//! Kept separate from `capy-proto` so evolving workspace features never bumps `PROTOCOL_VERSION`
//! or restarts the persistent PTY daemon `capyd`.

pub mod client;
pub mod local;
pub mod ops;
pub mod poll;
pub mod server;

pub use ops::{Call, Reply, Workspace};

use std::io::{self, Read, Write};

use capy_core::files::{ReadError, Version, WriteOutcome};
use capy_core::search::{FileMatches, Options as SearchOptions, Summary as SearchSummary};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Bump on any wire change, and also when the worker's behavior must reach servers that already
/// have a `capyd` installed: the probe reinstalls only on a version mismatch.
/// v3: plugin `exec` children die with the worker (`PR_SET_PDEATHSIG`).
/// v4: typed `Call`/`Reply` operations replace per-operation messages and JSON payloads, and
///     `Poll` subscriptions push samples instead of the UI polling.
/// v5: `GitDiscover`, `GitWorktrees` and multi-root `GitWatch`.
/// v6: `GitRefs`, `GitCompareFiles`, `GitCompareDiff`, `GitCompareDiffBatch`,
///     `GhPrFetch` (PR commits fetched with git), `GhPrInfo`, `CompareSummary.log` and extended `PullRequest` metadata.
/// v7: `LOCAL_REF` (`:local:`) support in `GitCompareFiles`, `GitCompareDiff` and `GitCompareDiffBatch`.
/// v8: `SpaceStateList`, `SpaceStateLoad`, `SpaceStateSave`, `SpaceStateDelete` (layout of a Space kept on its host, D41).
/// v9: `HandoffSummary` (summary of an agent's repository before it resumes in another Space, D44).
/// v10: `ProgramsInstalled` (agents offered by the new-tab menu).
/// v11: `NoteFileBytes` (note archives and media served with the note cap instead of the viewer cap).
/// v12: `AgentFiles` (skills and subagents of a Space and of the user's home).
/// v13: `AgentFile.readers` and `Scope::Bundled` (which agents read each skill, and the ones of plugins).
pub const WORKSPACE_RPC_VERSION: u32 = 13;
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

/// Client → worker. Operations go through [`ops::Call`]; the rest is connection state
/// (subscriptions and streams) that does not fit a request/reply.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum RpcRequest {
    Hello { version: u32 },
    Call { req: RpcId, call: Call },
    // Subscriptions: the latest value replaces the previous one (see `client::Subscriptions`).
    FsWatch { dirs: Vec<String> },
    FileWatch { paths: Vec<String> },
    GitWatch { roots: Vec<String> },
    /// Samples the worker takes on its own and pushes as `Polled` when they change (`poll`).
    Poll { specs: Vec<poll::PollSpec> },
    // Streaming search: one at a time, results pushed as they are found.
    SearchStart { id: u64, root: String, query: String, options: SearchOptions },
    SearchCancel,
}

/// Worker → client: replies to `Call`s and pushed events.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum RpcResponse {
    Welcome { version: u32 },
    Reply { req: RpcId, reply: Reply },
    Error { req: Option<RpcId>, message: String },
    FsChanged { dir: String },
    FileChanged { path: String },
    GitChanged,
    Polled { key: String, result: Result<Reply, String> },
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
        RpcResponse::Reply { req, .. } => Some(*req),
        RpcResponse::Error { req, .. } => *req,
        _ => None,
    }
}
