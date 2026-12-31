//! `capy ui …` and `capy mcp` (`capy_core::control`): the client side, and the window's side of
//! `ctl` requests from `ui.sock`.

use crate::focus::{connect_own, Replies};
use capy_core::browser::{self, Action, Outcome, Pool};
use capy_core::control::shelf::Shelf;
use capy_core::control::{self, Parsed, Reply, Request};
use capy_host::cmd;
use capy_host::HostState;
use capy_proto::{AgentState, SessionInfo};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Manager, State};

/// How long a command waits for the window.
const REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// A page may take this long to load or to run what the agent asked.
const WEB_TIMEOUT: Duration = Duration::from_secs(50);
const MAX_REPLY: u64 = 4 * 1024 * 1024;

#[derive(Clone, serde::Serialize)]
struct Asked {
    #[serde(flatten)]
    request: Request,
    /// The local capy terminal the caller runs in, found from its processes.
    session: Option<u64>,
    /// The git repository the request is about.
    repo: Option<PathBuf>,
    /// For `web-open`: the browser session of the caller.
    web: Option<Web>,
    /// For `ask`: who asks and where its context is.
    question: Option<Question>,
    /// For `board`: where its parts are.
    board: Option<Board>,
    /// For `board` and `board-log`: when the caller's terminal started. Another one may get its number one day.
    started: Option<u64>,
    version: &'static str,
}

impl Asked {
    fn new(request: Request, session: Option<u64>, repo: Option<PathBuf>) -> Self {
        Self { request, session, repo, web: None, question: None, board: None, started: None, version: env!("CARGO_PKG_VERSION") }
    }
}

#[derive(Clone, serde::Serialize)]
struct Question {
    id: String,
    /// The file with the context, when the agent gave one.
    context: Option<PathBuf>,
    agent: String,
    /// When its terminal started: another one may get the same number one day.
    started: u64,
}

#[derive(Clone, serde::Serialize)]
struct Board {
    id: String,
    text: Option<PathBuf>,
    html: Option<PathBuf>,
}

#[derive(Clone, serde::Serialize)]
struct Web {
    browser: &'static str,
    profile: String,
    /// The user lets this agent use the web; otherwise its panel asks first.
    allowed: bool,
}

/// The window's answer to a `ui-control` event.
#[tauri::command]
pub fn ui_control_reply(replies: State<Arc<Replies<Reply>>>, id: u64, reply: Reply) {
    replies.answer(id, reply);
}

/// Answers a `ctl` line that arrived through `stream`.
pub fn answer(app: &tauri::AppHandle, stream: &UnixStream, line: &str) -> Reply {
    let mut request = match control::parse_request_line(line) {
        Ok(request) => request,
        Err(message) => return Reply::refused(message),
    };
    let created = match create_note(&mut request) {
        Ok(created) => created,
        Err(message) => return Reply::refused(message),
    };
    let (session, repo) = (caller_session(stream), control::repo_of(&request));
    let replies = app.state::<Arc<Replies<Reply>>>();
    if request.command == "ask" {
        return ask(app, &replies, request, session).unwrap_or_else(Reply::refused);
    }
    if request.command == "board" {
        return board(app, &replies, request, session).unwrap_or_else(Reply::refused);
    }
    if request.command == "board-log" {
        let asked = started_of(app, session).map(|started| Asked { started, ..Asked::new(request, session, None) });
        return asked.and_then(|asked| Ok(replies.ask(app, "ui-control", asked, REPLY_TIMEOUT)?)).unwrap_or_else(Reply::refused);
    }
    if request.command.starts_with("web-") {
        return use_web(app, &replies, request, session, repo).unwrap_or_else(Reply::refused);
    }
    let answered = replies.ask(app, "ui-control", Asked::new(request, session, repo), REPLY_TIMEOUT);
    if let (Ok(Reply { ok: false, .. }), Some(note)) = (&answered, created) {
        let _ = std::fs::remove_file(note);
    }
    answered.unwrap_or_else(Reply::refused)
}

/// `web-…`: only `web-open` needs the window, to place the panel. The rest act on the page of the
/// caller's terminal, which the kernel tells: an agent cannot name another one.
fn use_web(app: &tauri::AppHandle, replies: &Replies<Reply>, request: Request, session: Option<u64>, repo: Option<PathBuf>) -> Result<Reply, String> {
    let terminal = session.ok_or("only an agent in a capy terminal can use the web: run this from that terminal")?;
    let profile = browser::agent_profile(terminal);
    let pool = app.state::<Arc<Pool>>();
    let outcome = if let Some(action) = Action::from_command(&request.command, &request.args) {
        pool.act(&profile, action)?
    } else {
        let browser = browser::first_installed().ok_or("no Chromium browser is installed (Chrome, Chromium, Brave, Vivaldi, Edge or Opera)")?;
        let (allowed, is_open) = (pool.is_allowed(&profile), pool.page_of(&profile).is_some());
        let web = Web { browser, profile: profile.clone(), allowed };
        let reply = replies.ask(app, "ui-control", Asked { web: Some(web), ..Asked::new(request, session, repo) }, REPLY_TIMEOUT)?;
        if !reply.ok || !allowed {
            return Ok(reply);
        }
        let url = reply.data["url"].as_str().filter(|url| browser::is_panel_url(url)).ok_or("the window gave no address")?;
        pool.arrive(&profile, url, is_open)?
    };
    Ok(match outcome {
        Outcome::Text(message) => Reply { ok: true, message, data: serde_json::Value::Null },
        Outcome::Picture(image) => Reply { ok: true, message: String::new(), data: serde_json::json!({ "image": image }) },
    })
}

/// `ask`: writes the context of the question, which the window shows in a panel.
fn ask(app: &tauri::AppHandle, replies: &Replies<Reply>, mut request: Request, session: Option<u64>) -> Result<Reply, String> {
    let nobody = "only an agent in a capy terminal can ask: run this from that terminal";
    let terminal = terminal_of(app, session.ok_or(nobody)?)?.ok_or(nobody)?;
    let agent = terminal.agent.ok_or(nobody)?;
    replies.admit()?;
    let shelf = Shelf::questions();
    let text = request.args.remove("text");
    let id = shelf.add(&[text.as_ref().and_then(|text| text.as_str()).unwrap_or_default()]).map_err(|e| e.to_string())?;
    let context = text.and_then(|_| shelf.path(&id, "md").ok());
    let question = Question { id: id.clone(), context, agent, started: terminal.started_unix };
    show(app, replies, &shelf, &id, Asked { question: Some(question), ..Asked::new(request, session, None) })
}

/// `board`: writes its two parts, which the window reads and shows in a panel.
fn board(app: &tauri::AppHandle, replies: &Replies<Reply>, mut request: Request, session: Option<u64>) -> Result<Reply, String> {
    let mut take = |name: &str| request.args.remove(name).and_then(|value| value.as_str().map(String::from)).filter(|text| !text.trim().is_empty());
    let (text, html) = (take("text"), take("html"));
    if text.is_none() && html.is_none() {
        return Err("a board needs text, html or both".into());
    }
    let started = started_of(app, session)?;
    replies.admit()?;
    let shelf = Shelf::boards();
    let id = shelf.add(&[text.as_deref().unwrap_or_default(), html.as_deref().unwrap_or_default()]).map_err(|e| e.to_string())?;
    let path = |part: Option<String>, extension| part.and_then(|_| shelf.path(&id, extension).ok());
    let board = Board { id: id.clone(), text: path(text, "md"), html: path(html, "html") };
    show(app, replies, &shelf, &id, Asked { board: Some(board), started, ..Asked::new(request, session, None) })
}

/// Hands the window something written in `shelf`. What is not shown leaves no files, and
/// does not push out the older ones.
fn show(app: &tauri::AppHandle, replies: &Replies<Reply>, shelf: &Shelf, id: &str, asked: Asked) -> Result<Reply, String> {
    let reply = replies.send(app, "ui-control", asked, REPLY_TIMEOUT);
    if may_show(&reply) {
        shelf.prune(id);
    } else {
        shelf.remove(id);
    }
    Ok(reply?)
}

/// Whether the window shows what it was given, or could still do it.
fn may_show(reply: &Result<Reply, &'static str>) -> bool {
    match reply {
        Ok(reply) => reply.ok,
        Err(why) => *why == crate::focus::NO_ANSWER,
    }
}

fn started_of(app: &tauri::AppHandle, session: Option<u64>) -> Result<Option<u64>, String> {
    Ok(session.map(|session| terminal_of(app, session)).transpose()?.flatten().map(|terminal| terminal.started_unix))
}

fn terminal_of(app: &tauri::AppHandle, session: u64) -> Result<Option<SessionInfo>, String> {
    let host = app.state::<Arc<HostState>>();
    Ok(cmd::term_list(&host, None)?.into_iter().find(|s| s.id == session && s.alive))
}

/// Where the answer to a question goes.
#[derive(serde::Deserialize)]
pub struct Asker {
    id: String,
    terminal: u64,
    started: u64,
    agent: String,
}

/// Time between the paste and Enter: an agent may still be reading the paste.
const PASTE_TIME: Duration = Duration::from_millis(150);

/// What happened with an answer.
#[derive(serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Delivery {
    Sent,
    /// Typed in the terminal; the user presses Enter.
    Typed,
    /// Another window already sent it.
    Taken,
}

/// Types the user's answer in the terminal of the agent that asked; `again` does it even if it was
/// already sent.
#[tauri::command]
pub async fn question_answer(app: tauri::AppHandle, asker: Asker, text: String, enter: bool, again: bool) -> Result<Delivery, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let shelf = Shelf::questions();
        // Before taking the turn, so that another window does not take for sent what is refused here.
        if !again && shelf.is_claimed(&asker.id) {
            return Ok(Delivery::Taken);
        }
        check_asker(terminal_of(&app, asker.terminal)?, &asker)?;
        let is_mine = shelf.claim(&asker.id).map_err(|e| format!("no se pudo reservar el envío: {e}"))?;
        if !is_mine && !again {
            return Ok(Delivery::Taken);
        }
        type_answer(&app, &asker, &text, enter).inspect_err(|_| {
            if is_mine {
                shelf.release(&asker.id);
            }
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Only for an agent that ended its turn: Enter would accept a permission request, and text would
/// interrupt its work.
fn check_asker(terminal: Option<SessionInfo>, asker: &Asker) -> Result<(), String> {
    let now = terminal.filter(|t| t.started_unix == asker.started).ok_or("la terminal del agente se cerró")?;
    if now.agent.as_ref() != Some(&asker.agent) {
        return Err(format!("{} ya no está en su terminal", asker.agent));
    }
    match now.agent_state {
        AgentState::Done | AgentState::Idle => Ok(()),
        AgentState::Working => Err(format!("{} todavía no terminó su turno", asker.agent)),
        AgentState::Waiting => Err(format!("{} muestra un aviso en su terminal: respóndelo primero", asker.agent)),
    }
}

fn type_answer(app: &tauri::AppHandle, asker: &Asker, text: &str, enter: bool) -> Result<Delivery, String> {
    check_asker(terminal_of(app, asker.terminal)?, asker)?;
    let host = app.state::<Arc<HostState>>();
    let send = |data: String| cmd::term_input(&host, None, asker.terminal, data);
    send(control::paste_of(text))?;
    if !enter {
        return Ok(Delivery::Typed);
    }
    std::thread::sleep(PASTE_TIME);
    // It may have started something in the meantime. The text is there, so this is not a failure:
    // trying again would type it twice.
    let is_ready = terminal_of(app, asker.terminal).and_then(|terminal| check_asker(terminal, asker)).is_ok();
    Ok(if is_ready && send("\r".into()).is_ok() { Delivery::Sent } else { Delivery::Typed })
}

/// `note`: creates the empty note that the window fills and opens, and adds its `path` to the request. The caller never
/// chooses the folder: a sandboxed agent must not be able to write outside its sandbox through capy.
fn create_note(request: &mut Request) -> Result<Option<PathBuf>, String> {
    if request.command != "note" {
        return Ok(None);
    }
    let title = request.args.get("title").and_then(|value| value.as_str()).unwrap_or_default();
    let state = capy_core::state::state_dir();
    let path = capy_note::archive::create_titled(&state.join("agent-notes"), &state.join("notes"), title)?;
    request.args.insert("path".into(), path.to_string_lossy().into());
    Ok(Some(path))
}

fn caller_session(stream: &UnixStream) -> Option<u64> {
    let caller = crate::askpass::peer(stream)?.pid;
    let daemon = UnixStream::connect(capy_proto::default_socket_path()).ok()?;
    let capyd = crate::askpass::peer(&daemon)?.pid;
    control::session_of(caller, capyd)
}

fn send(request: &Request) -> Reply {
    exchange(request).unwrap_or_else(Reply::refused)
}

fn exchange(request: &Request) -> Result<Reply, String> {
    let stopped = "capy is not running, or this sandbox cannot reach it";
    let mut stream = connect_own().ok_or(stopped)?;
    let _ = stream.set_read_timeout(Some(if request.command.starts_with("web-") { WEB_TIMEOUT } else { REPLY_TIMEOUT + Duration::from_secs(1) }));
    let line = control::request_line(request);
    if line.len() > control::MAX_REQUEST {
        return Err("the request is too large".into());
    }
    // A window that refuses a request may answer before it has read all of it.
    let sent = stream.write_all(line.as_bytes());
    let mut reply = String::new();
    let read = BufReader::new(stream).take(MAX_REPLY).read_line(&mut reply);
    if reply.is_empty() {
        sent.map_err(|_| stopped)?;
    }
    read.map_err(|_| "capy did not answer")?;
    serde_json::from_str(&reply).map_err(|_| "capy did not answer; it may be an older version: restart it".into())
}

/// `capy ui …`. Returns the exit code.
pub fn cli(args: &[String]) -> i32 {
    let (request, json) = match control::parse_args(args, &folder(), std::io::stdin()) {
        Ok(Parsed::Help(text)) => return print(&text, 0),
        Ok(Parsed::Send { request, json }) => (request, json),
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    let reply = send(&request);
    let code = i32::from(!reply.ok);
    if json {
        return print(&serde_json::to_string(&reply).unwrap_or_default(), code);
    }
    if !reply.ok {
        eprintln!("{}", reply.message);
        return code;
    }
    match control::save_picture(&reply) {
        Some(Ok(path)) => print(&path.to_string_lossy(), code),
        Some(Err(message)) => {
            eprintln!("{message}");
            1
        }
        None => print(&reply.message, code),
    }
}

/// Prints without panicking when the reader is gone (`capy ui … | head`).
fn print(text: &str, code: i32) -> i32 {
    if !text.is_empty() {
        let _ = writeln!(std::io::stdout(), "{text}");
    }
    code
}

/// The shell's folder as the user sees it, with its links.
fn folder() -> PathBuf {
    let real = std::env::current_dir().unwrap_or_default();
    let shown = std::env::var_os("PWD").map(PathBuf::from).filter(|p| p.is_absolute());
    let same = |p: &PathBuf| std::fs::canonicalize(p).is_ok_and(|p| std::fs::canonicalize(&real).is_ok_and(|r| r == p));
    shown.filter(same).unwrap_or(real)
}

/// `capy mcp`: serves until its input closes, or connects an agent. Returns the exit code.
pub fn mcp(args: &[String]) -> i32 {
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return print(&control::connect::usage(), 0);
    }
    if !args.is_empty() {
        let done = std::env::current_exe().map_err(|e| e.to_string()).and_then(|capy| control::connect::run(args, &capy));
        return match done {
            Ok(text) => print(&text, 0),
            Err(message) => {
                eprintln!("{message}");
                1
            }
        };
    }
    let served = control::mcp::serve(std::io::stdin().lock(), std::io::stdout().lock(), &folder(), send);
    i32::from(served.inspect_err(|e| eprintln!("capy mcp: {e}")).is_err())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_window_may_show_keeps_its_files() {
        let shown = |ok| Ok(Reply { ok, message: String::new(), data: serde_json::Value::Null });
        assert!(may_show(&shown(true)) && may_show(&Err(crate::focus::NO_ANSWER)));
        assert!(!may_show(&shown(false)) && !may_show(&Err("too many commands; try again in a second")));
    }

    #[test]
    fn an_answer_only_reaches_the_agent_that_asked_when_its_turn_is_over() {
        let asker = Asker { id: "q".into(), terminal: 7, started: 5, agent: "claude".into() };
        let check = |agent: Option<&str>, agent_state, started_unix| {
            let info = SessionInfo { id: 7, cwd: None, argv: vec![], title: None, cols: 80, rows: 24, exit_code: None, alive: true, started_unix, agent: agent.map(String::from), agent_state };
            check_asker(Some(info), &asker)
        };
        assert_eq!(check(Some("claude"), AgentState::Done, 5), Ok(()));
        assert_eq!(check(Some("claude"), AgentState::Idle, 5), Ok(()));
        assert!(check(Some("claude"), AgentState::Working, 5).is_err());
        assert!(check(Some("claude"), AgentState::Waiting, 5).is_err(), "Enter would accept a permission request");
        assert!(check(Some("codex"), AgentState::Done, 5).is_err());
        assert!(check(None, AgentState::Idle, 5).is_err());
        assert!(check(Some("claude"), AgentState::Done, 6).is_err(), "another terminal with the same number");
        assert!(check_asker(None, &asker).is_err());
    }
}
