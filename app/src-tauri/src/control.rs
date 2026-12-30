//! `capy ui …` and `capy mcp` (`capy_core::control`): the client side, and the window's side of
//! `ctl` requests from `ui.sock`.

use crate::focus::{connect_own, Replies};
use capy_core::browser::{self, Action, Outcome, Pool};
use capy_core::control::{self, Parsed, Reply, Request};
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
    version: &'static str,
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
    if request.command.starts_with("web-") {
        return use_web(app, &replies, request, session, repo).unwrap_or_else(Reply::refused);
    }
    let answered = replies.ask(app, "ui-control", Asked { request, session, repo, web: None, version: env!("CARGO_PKG_VERSION") }, REPLY_TIMEOUT);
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
        let reply = replies.ask(app, "ui-control", Asked { request, session, repo, web: Some(web), version: env!("CARGO_PKG_VERSION") }, REPLY_TIMEOUT)?;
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
    stream.write_all(line.as_bytes()).map_err(|_| stopped)?;
    let mut reply = String::new();
    BufReader::new(stream).take(MAX_REPLY).read_line(&mut reply).map_err(|_| "capy did not answer")?;
    serde_json::from_str(&reply).map_err(|_| "capy did not answer; it may be an older version: restart it".into())
}

/// `capy ui …`. Returns the exit code.
pub fn cli(args: &[String]) -> i32 {
    let (request, json) = match control::parse_args(args, &folder()) {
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
