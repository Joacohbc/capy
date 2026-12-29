//! Wire protocol between the capy UI and the `capyd` daemon.
//!
//! Every message is a little-endian `u32` length prefix followed by a `postcard` payload.

use std::io::{self, Read, Write};
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use capy_agents::Rule;
use serde::{Deserialize, Serialize};

/// Bumped on any incompatible change; the UI refuses to talk to a daemon with another value.
pub const PROTOCOL_VERSION: u32 = 5;
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

pub type SessionId = u64;
pub type RequestId = u64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpawnSpec {
    pub cwd: Option<PathBuf>,
    /// Empty means the user's login shell.
    pub argv: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelectKind {
    Simple,
    Word,
    Line,
}

/// Coding agent the daemon recognizes in a session's foreground process.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSpec {
    pub name: String,
    /// Process names (`comm` or argv basenames) that identify the agent.
    pub matches: Vec<String>,
    /// Screen substrings meaning the agent waits for the user (permission prompts, etc.).
    pub prompts: Vec<String>,
    /// Version of `rules`, only to report it; empty for an agent without rules.
    pub rules_version: String,
    /// How its screen looks in each state; without a match, activity and `prompts` decide.
    pub rules: Vec<Rule>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentState {
    /// No agent in the foreground.
    #[default]
    Idle,
    /// The agent printed output in the last seconds.
    Working,
    /// The agent rang the bell, sent a notification, shows a prompt or went quiet.
    Waiting,
    /// The agent exited and the user has not typed since.
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMsg {
    Hello { version: u32, client: String },
    Spawn { req: RequestId, spec: SpawnSpec },
    Attach { req: RequestId, id: SessionId },
    Detach { id: SessionId },
    Input { id: SessionId, bytes: Vec<u8> },
    Resize { id: SessionId, cols: u16, rows: u16 },
    Scroll { id: SessionId, lines: i32 },
    Frame { req: RequestId, id: SessionId, full: bool },
    SelectStart { id: SessionId, col: u16, row: u16, kind: SelectKind },
    SelectUpdate { id: SessionId, col: u16, row: u16 },
    SelectClear { id: SessionId },
    SelectionText { req: RequestId, id: SessionId },
    List { req: RequestId },
    Kill { id: SessionId },
    /// Current working directory of the session's shell.
    Cwd { req: RequestId, id: SessionId },
    /// Replaces the agents the daemon detects (defaults until a client sends this).
    SetAgents { agents: Vec<AgentSpec> },
    /// Looks up saved recovery metadata/scrollback for a previous session on this daemon's host.
    SavedSession { req: RequestId, id: SessionId },
    /// Removes saved recovery metadata and scrollback for one session.
    ClearSavedSession { id: SessionId },
    /// Removes all saved recovery metadata and scrollback files on this daemon's host.
    ClearRecovery { req: RequestId },
    /// Asks how the daemon decided the state of the session's agent.
    ExplainAgent { req: RequestId, id: SessionId },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSessionInfo {
    pub session_id: SessionId,
    pub cwd: Option<PathBuf>,
    pub agent: Option<String>,
    pub conversation_id: Option<String>,
    /// Configuration folder the agent ran with, when it was not the default one.
    pub config_dir: Option<PathBuf>,
    pub saved_unix: u64,
    pub has_scrollback: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: SessionId,
    pub cwd: Option<PathBuf>,
    pub argv: Vec<String>,
    pub title: Option<String>,
    pub cols: u16,
    pub rows: u16,
    pub exit_code: Option<i32>,
    pub alive: bool,
    pub started_unix: u64,
    pub agent: Option<String>,
    pub agent_state: AgentState,
}

/// How the daemon decided an agent's state. Never carries text from the screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentReport {
    pub agent: String,
    pub state: AgentState,
    /// Rule that matched at the last look; `None` means activity, bell and `prompts` decided.
    pub rule: Option<String>,
    pub rules_version: String,
    /// Where the conversation id came from; `None` while it is unknown.
    pub conversation_source: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DaemonMsg {
    Welcome { version: u32, daemon_version: String },
    Spawned { req: RequestId, info: SessionInfo },
    Attached { req: RequestId, info: SessionInfo },
    Sessions { req: RequestId, sessions: Vec<SessionInfo> },
    Frame { req: RequestId, id: SessionId, bytes: Vec<u8> },
    SelectionText { req: RequestId, text: Option<String> },
    Cwd { req: RequestId, path: Option<PathBuf> },
    Error { req: Option<RequestId>, message: String },
    Dirty { id: SessionId },
    Exited { id: SessionId, code: Option<i32> },
    Title { id: SessionId, title: Option<String> },
    Bell { id: SessionId },
    Agent { id: SessionId, agent: Option<String>, state: AgentState },
    SavedSession { req: RequestId, session: Option<SavedSessionInfo> },
    ClearedRecovery { req: RequestId, count: u64 },
    /// `None` when no agent runs in the session's foreground.
    AgentExplained { req: RequestId, report: Option<AgentReport> },
}

pub fn write_msg<W: Write, T: Serialize>(w: &mut W, msg: &T) -> io::Result<()> {
    let payload = postcard::to_stdvec(msg).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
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
    if len > MAX_MESSAGE_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("message too large: {len} bytes")));
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)?;
    postcard::from_bytes(&payload).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// True for payloads that were framed correctly but could not be decoded (unknown message from a
/// newer peer); the connection is still usable.
pub fn is_decode_error(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::InvalidData && e.get_ref().is_some_and(|inner| inner.is::<postcard::Error>())
}

/// Default socket: `$XDG_RUNTIME_DIR/capy/capyd.sock`, falling back to `/tmp/capy-<uid>/capyd.sock`.
pub fn default_socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(|d| PathBuf::from(d).join("capy"))
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/capy-{}", current_uid())));
    dir.join("capyd.sock")
}

fn current_uid() -> u32 {
    std::fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_round_trip_through_framing() {
        let msgs = vec![
            ClientMsg::Hello { version: PROTOCOL_VERSION, client: "test".into() },
            ClientMsg::Spawn {
                req: 7,
                spec: SpawnSpec { cwd: Some("/tmp".into()), argv: vec!["sh".into()], env: vec![], cols: 80, rows: 24 },
            },
            ClientMsg::Input { id: 3, bytes: b"ls\r".to_vec() },
            ClientMsg::SetAgents {
                agents: vec![AgentSpec { name: "claude".into(), rules_version: "1".into(), rules: capy_agents::catalog()[0].rules.clone(), ..AgentSpec::default() }],
            },
        ];
        let mut wire = Vec::new();
        for m in &msgs {
            write_msg(&mut wire, m).unwrap();
        }
        let mut reader = wire.as_slice();
        for m in &msgs {
            assert_eq!(&read_msg::<_, ClientMsg>(&mut reader).unwrap(), m);
        }
    }

    #[test]
    fn oversized_length_prefix_is_rejected() {
        let mut wire = ((MAX_MESSAGE_BYTES + 1) as u32).to_le_bytes().to_vec();
        wire.extend_from_slice(&[0; 8]);
        let err = read_msg::<_, DaemonMsg>(&mut wire.as_slice()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn garbage_payload_is_a_recoverable_decode_error() {
        let mut wire = 3u32.to_le_bytes().to_vec();
        wire.extend_from_slice(&[0xff, 0xff, 0xff]);
        write_msg(&mut wire, &ClientMsg::List { req: 1 }).unwrap();
        let mut reader = wire.as_slice();
        let err = read_msg::<_, DaemonMsg>(&mut reader).unwrap_err();
        assert!(is_decode_error(&err));
        assert_eq!(read_msg::<_, ClientMsg>(&mut reader).unwrap(), ClientMsg::List { req: 1 });
    }
}
