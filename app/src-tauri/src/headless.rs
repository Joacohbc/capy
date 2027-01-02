//! The memory and the bus of the agents when no window answers (D83): the command does the work in
//! its own process. `capyd` tells the terminals, and the saved Spaces where each one is.

use crate::askpass::{peer, same_user};
use capy_core::control::{self, Reply, Request};
use capy_core::recovery::TerminalRecoveryStore;
use capy_core::space_memory::{self, Around, Author, Memory, Near, Open};
use capy_core::space_state::SpaceStore;
use capy_core::state::state_dir;
use capy_proto::{default_socket_path, is_decode_error, read_msg, write_msg, ClientMsg, DaemonMsg, SessionInfo, PROTOCOL_VERSION};
use std::fs::File;
use std::io::{BufReader, ErrorKind};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

pub const UNKNOWN_TERMINAL: &str = "this terminal is unknown: an invited agent uses --as <code> or CAPY_INVITE";
const DAEMON_TIMEOUT: Duration = Duration::from_secs(5);
const NO_TERMINAL: &str = "only an agent in a capy terminal, in a Space of this machine (not over SSH), shares a memory: run this from that terminal, or an invited agent uses --as <code> or CAPY_INVITE";
const HIDDEN_HINT: &str = "With the window of capy closed, a sandbox hides which terminal this is: run this outside of the sandbox, or tell the user to open capy";
const NO_PLACE: &str = "capy is not open, and its saved Spaces do not tell which one this terminal is in (the one of who invited, for a guest): it is new, or it was just moved. Open capy once";
const OTHER_VERSION: &str = "capy was updated, but its daemon is still of another version, so the memory and the messages do not work: tell the user, who has to close its terminals and open capy again";

/// `capyd` and its open terminals, at this moment.
struct Terminals {
    capyd: i32,
    open: Vec<SessionInfo>,
}

/// Answers one of [`space_memory::COMMANDS`].
pub fn answer(request: &Request, files: &[File]) -> Reply {
    let caller = i32::try_from(std::process::id()).unwrap_or_default();
    let done = terminals(&default_socket_path()).and_then(|now| {
        let session = control::session_of(caller, now.capyd);
        run(request, files, session, &now).map_err(|why| match session {
            None if request.guest.is_none() && control::is_from_service(caller) => format!("{why}. {}", control::SHARED_HINT),
            None if why == NO_TERMINAL && std::fs::read_to_string("/proc/self/uid_map").is_ok_and(|map| is_own_user_space(&map)) => format!("{why}. {HIDDEN_HINT}"),
            _ => why,
        })
    });
    done.unwrap_or_else(|why| Reply::refused(with_sandbox_hint(why)))
}

/// A sandbox like `bwrap` runs in one, where the system hides the environment of what is outside.
fn is_own_user_space(uid_map: &str) -> bool {
    !uid_map.split_whitespace().eq(["0", "0", "4294967295"])
}

/// Says what to do when the system refused it, in an error of capy or of git.
fn with_sandbox_hint(why: String) -> String {
    if !["Permission denied", "Read-only file system", "Operation not permitted"].iter().any(|denied| why.contains(denied)) {
        return why;
    }
    format!("{why}. If this command runs in a sandbox, run it outside of it, or let it reach {} and write in {}", default_socket_path().display(), state_dir().display())
}

fn run(request: &Request, files: &[File], session: Option<u64>, now: &Terminals) -> Result<Reply, String> {
    if request.space.is_some() {
        return Err(format!("{} is only about the Space of this terminal: it takes no space", request.command));
    }
    let root = space_memory::root();
    let guest = request.guest.as_deref().map(|code| space_memory::guest_of(&root, code.trim(), &opened(&now.open))).transpose()?;
    let terminal = space_memory::asker_terminal(session, guest.as_ref()).ok_or(NO_TERMINAL)?;
    let info = now.open.iter().find(|info| info.id == terminal).ok_or("the terminal was closed")?;
    let spaces = SpaceStore::new(state_dir().join("spaces")).list().map_err(|e| format!("could not read the saved Spaces: {e}"))?;
    let place = |info: &SessionInfo| space_memory::place_of(&spaces, (info.id, info.started_unix));
    let space = place(info).ok_or(NO_PLACE)?;
    let near = match request.command.as_str() {
        "peers" | "tell" => now.open.iter().filter(|other| place(other).is_some_and(|other| other.id == space.id)).filter_map(near_of).collect(),
        _ => vec![],
    };
    let author = guest.unwrap_or_else(|| Author { agent: info.agent.clone(), conversation: conversation_of(info), guest: None, code: None, terminal, started: info.started_unix });
    let memory = Memory::new(&root, space, space_memory::last_texts(&root))?;
    let files = control::read_held(request, files)?;
    let around = Around { near, files, open: &|| Ok(opened(&terminals(&default_socket_path())?.open)), is_gone: &|| false };
    space_memory::serve(&memory, request, &author, &around)
}

fn near_of(info: &SessionInfo) -> Option<Near> {
    Some(Near { agent: info.agent.clone()?, terminal: info.id })
}

fn opened(all: &[SessionInfo]) -> Vec<Open> {
    all.iter().map(|info| (info.id, info.started_unix)).collect()
}

/// The conversation that the agent of a terminal has now.
pub fn conversation_of(info: &SessionInfo) -> Option<String> {
    let saved = TerminalRecoveryStore::new(state_dir().join("terminals")).get(info.id);
    saved.filter(|saved| saved.agent.is_some() && saved.agent == info.agent).and_then(|saved| saved.conversation_id)
}

/// Asks `capyd`, which is never started for this.
fn terminals(socket: &Path) -> Result<Terminals, String> {
    let mut stream = UnixStream::connect(socket).map_err(|e| match e.kind() {
        ErrorKind::NotFound | ErrorKind::ConnectionRefused => "capy is not running, or this sandbox cannot see it".to_string(),
        _ => format!("capy is not open, and its daemon cannot be reached: {e}"),
    })?;
    let capyd = peer(&stream).filter(|_| same_user(&stream)).ok_or("the daemon of capy is not of this user")?.pid;
    let silent = |e: std::io::Error| if is_decode_error(&e) { OTHER_VERSION.to_string() } else { format!("the daemon of capy did not answer: {e}") };
    stream.set_read_timeout(Some(DAEMON_TIMEOUT)).map_err(silent)?;
    let mut input = BufReader::new(stream.try_clone().map_err(silent)?);
    write_msg(&mut stream, &ClientMsg::Hello { version: PROTOCOL_VERSION, client: "capy ui".into() }).map_err(silent)?;
    if !matches!(read_msg(&mut input).map_err(silent)?, DaemonMsg::Welcome { .. }) {
        return Err(OTHER_VERSION.into());
    }
    write_msg(&mut stream, &ClientMsg::List { req: 1 }).map_err(silent)?;
    let end = Instant::now() + DAEMON_TIMEOUT;
    // It also tells every client what happens in the terminals.
    while Instant::now() < end {
        if let DaemonMsg::Sessions { sessions, .. } = read_msg(&mut input).map_err(silent)? {
            return Ok(Terminals { capyd, open: sessions.into_iter().filter(|info| info.alive).collect() });
        }
    }
    Err("the daemon of capy did not answer in time".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sandbox_has_its_own_users() {
        assert!(!is_own_user_space("         0          0 4294967295\n"));
        assert!(is_own_user_space("      1000       1000          1\n"));
    }
}
