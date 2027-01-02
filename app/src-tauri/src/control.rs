//! `capy ui …` and `capy mcp` (`capy_core::control`): the client side, and the window's side of
//! `ctl` requests from `ui.sock`.

use crate::focus::{connect_own, Replies, Turn, MAX_WAITING, NO_ANSWER};
use capy_core::browser::{self, Action, Outcome, Pool};
use capy_core::control::asker::{in_front_of, Process};
use capy_core::control::shelf::Shelf;
use capy_core::control::{self, Parsed, Reply, Request};
use capy_core::recovery::TerminalRecoveryStore;
use capy_core::screens::Screen;
use capy_core::space_memory::{self, Author, BusTarget, Memory, Near, Open, Target};
use capy_host::cmd;
use capy_host::HostState;
use capy_proto::SessionInfo;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{Manager, State};

/// How long a command waits for the window.
const REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// A page may take this long to load or to run what the agent asked.
const WEB_TIMEOUT: Duration = Duration::from_secs(50);
/// Writing the shared memory waits for the other writers and runs git.
const MEMORY_TIMEOUT: Duration = Duration::from_secs(40);
/// Several agents may save something at the same moment.
const ADMIT_TIME: Duration = Duration::from_secs(5);
const MAX_REPLY: u64 = 4 * 1024 * 1024;
/// Seconds of one request of `listen`: less than what the clients of MCP give to a tool.
const LISTEN_SLICE: u64 = 50;
/// How often a listening guest checks that its inviting terminal is still open.
const GUEST_CHECK: Duration = Duration::from_secs(5);
/// How long `capy ui listen` waits for a capy that restarts.
const RESTART_TIME: Duration = Duration::from_secs(120);
static WAITING: AtomicUsize = AtomicUsize::new(0);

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
    /// For `screens`: the screens of the browsers connected to this machine.
    screens: Option<Vec<Screen>>,
    version: &'static str,
}

impl Asked {
    fn new(request: Request, session: Option<u64>, repo: Option<PathBuf>) -> Self {
        Self { request, session, repo, web: None, question: None, board: None, started: None, screens: None, version: env!("CARGO_PKG_VERSION") }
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
    /// The foreground process of its terminal when it asked, to know later whether Enter is safe.
    process: Option<Process>,
}

#[derive(Clone, serde::Serialize)]
struct Board {
    id: String,
    text: Option<PathBuf>,
    html: Option<PathBuf>,
    /// For a change: when the window accepted it.
    at: Option<u64>,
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
    let session = caller_session(stream);
    respond(app, stream, session, line)
}

fn respond(app: &tauri::AppHandle, stream: &UnixStream, session: Option<u64>, line: &str) -> Reply {
    let mut request = match control::parse_request_line(line) {
        Ok(request) => request,
        Err(message) => return with_shared_hint(Reply::refused(message), stream, session, false),
    };
    let names_guest = request.guest.is_some();
    let reply = match create_note(&mut request) {
        Ok(created) => dispatch(app, stream, session, request, created),
        Err(message) => Reply::refused(message),
    };
    with_shared_hint(reply, stream, session, names_guest)
}

fn with_shared_hint(mut reply: Reply, stream: &UnixStream, session: Option<u64>, names_guest: bool) -> Reply {
    if !reply.ok && session.is_none() && !names_guest && crate::askpass::peer(stream).is_some_and(|peer| control::is_from_service(peer.pid)) {
        reply.message = format!("{}. {}", reply.message, control::SHARED_HINT);
    }
    reply
}

fn dispatch(app: &tauri::AppHandle, stream: &UnixStream, session: Option<u64>, request: Request, created: Option<PathBuf>) -> Reply {
    let repo = control::repo_of(&request);
    let replies = app.state::<Arc<Replies<Reply>>>();
    if request.command == "ask" {
        return ask(app, &replies, request, session, stream).unwrap_or_else(Reply::refused);
    }
    if request.command == "board" {
        return board(app, &replies, request, session).unwrap_or_else(Reply::refused);
    }
    if request.command == "board-log" {
        let asked = started_of(app, session).map(|started| Asked { started, ..Asked::new(request, session, None) });
        return asked.and_then(|asked| Ok(replies.ask(app, "ui-control", asked, REPLY_TIMEOUT)?)).unwrap_or_else(Reply::refused);
    }
    if space_memory::COMMANDS.contains(&request.command.as_str()) {
        return memory(app, &replies, stream, request, session).unwrap_or_else(Reply::refused);
    }
    if request.command == "report" {
        return report(app, &replies, request, session).unwrap_or_else(Reply::refused);
    }
    if request.command.starts_with("web-") {
        return use_web(app, &replies, request, session, repo).unwrap_or_else(Reply::refused);
    }
    if request.command == "screens" {
        let screens = capy_core::screens::all(&capy_core::screens::default_dir());
        let asked = Asked { screens: Some(screens), ..Asked::new(request, session, repo) };
        return replies.ask(app, "ui-control", asked, REPLY_TIMEOUT).unwrap_or_else(Reply::refused);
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

/// The commands of the shared memory: the window only tells the Space of the terminal, and who a
/// message is for.
fn memory(app: &tauri::AppHandle, replies: &Replies<Reply>, stream: &UnixStream, mut request: Request, session: Option<u64>) -> Result<Reply, String> {
    replies.admit_within(ADMIT_TIME)?;
    let guest = match request.guest.take() {
        Some(code) => match space_memory::guest_of(&space_memory::root(), &code, &open_terminals(app)?) {
            Ok(author) => Some(author),
            Err(message) => return Ok(Reply::refused(message)),
        },
        None => None,
    };
    let terminal = asker_terminal(session, guest.as_ref());
    let mut told = replies.send(app, "ui-control", Asked::new(request.clone(), terminal, None), REPLY_TIMEOUT)?;
    if !told.ok {
        return Ok(told);
    }
    let memory = take_memory(&mut told)?.ok_or("the window did not tell the Space")?;
    let terminal = terminal.ok_or("this terminal is unknown: an invited agent uses --as <code> or CAPY_INVITE")?;
    let author = match guest {
        Some(author) => author,
        None => author_of(app, terminal)?.0,
    };
    let text = |name: &str| request.args.get(name).and_then(|text| text.as_str());
    let many = |name: &str| request.args.get(name).and_then(|list| list.as_array()).into_iter().flatten().filter_map(|text| text.as_str()).collect::<Vec<_>>();
    let mut reply = match request.command.as_str() {
        "invite" => {
            let name = text("name").unwrap_or_default();
            if request.args.get("end").and_then(|end| end.as_bool()) == Some(true) {
                memory.dismiss(name, &author)?
            } else {
                memory.invite(name, &many("topics"), &many("global-topics"), &author, &open_terminals(app)?)?
            }
        }
        "connect" => {
            memory.connect(text("name").unwrap_or_default(), &topics_of(&request.args, "topics")?, &topics_of(&request.args, "global-topics")?, &author, &open_terminals(app)?)?
        }
        "topic" => {
            let is = |name: &str| request.args.get(name).is_some_and(|value| value == true);
            if is("end") == is("leave") {
                return Err("choose one: end, when its work is done, or leave, to hear it no more".into());
            }
            memory.topic_done(text("name").unwrap_or_default(), is("global"), is("end"), &author)?
        }
        "peers" => memory.peers(&near(&mut told)?, &author, &open_terminals(app)?)?,
        "tell" => {
            let target = target_of(text("to"), text("topic"), request.args.get("global").is_some_and(|global| global == true))?;
            memory.tell(target, text("text").unwrap_or_default(), &many("files"), request.args.get("reply-to").and_then(|number| number.as_u64()), &near(&mut told)?, &author, &open_terminals(app)?)?
        }
        "listen" => {
            let _turn = Turn::take(&WAITING, MAX_WAITING).ok_or("too many agents listen at once; try again when one ends")?;
            let mut checked = Instant::now();
            let mut heard = memory.listen(listen_time(&request), &author, || {
                if is_gone(stream) {
                    return true;
                }
                if author.guest.is_none() || checked.elapsed() < GUEST_CHECK {
                    return false;
                }
                checked = Instant::now();
                !open_terminals(app).is_ok_and(|open| open.contains(&(author.terminal, author.started)))
            })?;
            heard.message += memory.name_reminder(&author);
            return Ok(heard);
        }
        _ => memory.run(&request, &author)?,
    };
    reply.message += &if request.command == "messages" { memory.name_reminder(&author).into() } else { memory.reminders(&author) };
    Ok(reply)
}

/// An empty list could be read as leaving them all, and as not changing them.
fn topics_of<'a>(args: &'a serde_json::Map<String, serde_json::Value>, name: &str) -> Result<Vec<&'a str>, String> {
    match args.get(name).and_then(|list| list.as_array()) {
        Some(list) if list.is_empty() => Err(format!("{name} is empty: leave it out to keep the topics you have, or use topic with leave to hear one no more")),
        list => Ok(list.into_iter().flatten().filter_map(|topic| topic.as_str()).collect()),
    }
}

fn target_of<'a>(to: Option<&'a str>, topic: Option<&'a str>, is_global: bool) -> Result<BusTarget<'a>, String> {
    match (to, topic, is_global) {
        (Some(to), None, false) => Ok(BusTarget::One(to)),
        (None, Some(topic), false) => Ok(BusTarget::Topic(topic)),
        (None, Some(topic), true) => Ok(BusTarget::GlobalTopic(topic)),
        (None, None, true) => Ok(BusTarget::Global),
        (None, None, false) => Ok(BusTarget::Space),
        _ => Err("choose only one: an agent, or a topic, or global".into()),
    }
}

/// The agents of the Space, which the window told.
fn near(told: &mut Reply) -> Result<Vec<Near>, String> {
    serde_json::from_value(told.data["near"].take()).map_err(|e| e.to_string())
}

fn open_terminals(app: &tauri::AppHandle) -> Result<Vec<Open>, String> {
    cmd::open_terminals(&app.state::<Arc<HostState>>())
}

fn listen_time(request: &Request) -> Duration {
    Duration::from_secs(asked_seconds(request).unwrap_or(LISTEN_SLICE))
}

fn asked_seconds(request: &Request) -> Option<u64> {
    request.args.get("seconds").and_then(|seconds| seconds.as_u64())
}

/// The client closed its side, or was stopped.
fn is_gone(stream: &UnixStream) -> bool {
    let mut byte = [0u8; 1];
    // SAFETY: the buffer holds the one byte that is asked for, and the descriptor is open.
    let got = unsafe { libc::recv(stream.as_raw_fd(), byte.as_mut_ptr().cast(), 1, libc::MSG_PEEK | libc::MSG_DONTWAIT) };
    got == 0 || (got < 0 && std::io::Error::last_os_error().kind() != std::io::ErrorKind::WouldBlock)
}

/// `report`: the window shows it, and the result of a turn also stays in the memory of the Space.
fn report(app: &tauri::AppHandle, replies: &Replies<Reply>, request: Request, session: Option<u64>) -> Result<Reply, String> {
    let summary = request.args.get("text").and_then(|text| text.as_str()).unwrap_or_default().to_string();
    let cwd = request.cwd.clone();
    // A result must not be lost because many agents end at once.
    replies.admit_within(ADMIT_TIME)?;
    let mut reply = replies.send(app, "ui-control", Asked::new(request, session, None), REPLY_TIMEOUT)?;
    let keep = || -> Result<(), String> {
        let (Some(memory), Some(terminal)) = (take_memory(&mut reply)?, session) else { return Ok(()) };
        let (author, folder) = author_of(app, terminal)?;
        let work = folder.or(cwd).map(|folder| space_memory::work_of(&folder)).unwrap_or_default();
        memory.finished(&author, &summary, work)?;
        reply.message += &memory.reminders(&author);
        Ok(())
    };
    if let Err(e) = keep() {
        reply.message += &format!("; not saved in the memory of the Space: {e}");
    }
    Ok(reply)
}

/// The memory that the window named in its reply, which no longer says it.
fn take_memory(reply: &mut Reply) -> Result<Option<Memory>, String> {
    let Some(target) = reply.data.as_object_mut().and_then(|data| data.remove("memory")) else { return Ok(None) };
    let Target { space, texts } = serde_json::from_value(target).map_err(|e| e.to_string())?;
    Memory::new(&space_memory::root(), space, texts).map(Some)
}

/// The terminal whose Space and agents the request asks about.
fn asker_terminal(caller: Option<u64>, guest: Option<&Author>) -> Option<u64> {
    match guest {
        Some(author) => Some(author.terminal),
        None => caller,
    }
}

/// The agent of a terminal with its conversation, and the folder where the terminal is.
fn author_of(app: &tauri::AppHandle, terminal: u64) -> Result<(Author, Option<PathBuf>), String> {
    let info = terminal_of(app, terminal)?.ok_or("the terminal was closed")?;
    let saved = TerminalRecoveryStore::new(capy_core::state::state_dir().join("terminals")).get(terminal);
    let conversation = saved.filter(|saved| saved.agent.is_some() && saved.agent == info.agent).and_then(|saved| saved.conversation_id);
    let host = app.state::<Arc<HostState>>();
    let folder = cmd::term_cwd(&host, None, terminal).ok().flatten().map(PathBuf::from).or(info.cwd);
    Ok((Author { agent: info.agent, conversation, guest: None, code: None, terminal, started: info.started_unix }, folder))
}

/// `ask`: writes the context of the question, which the window shows in a panel.
fn ask(app: &tauri::AppHandle, replies: &Replies<Reply>, mut request: Request, session: Option<u64>, stream: &UnixStream) -> Result<Reply, String> {
    let nobody = "only an agent in a capy terminal can ask: run this from that terminal";
    let terminal = terminal_of(app, session.ok_or(nobody)?)?.ok_or(nobody)?;
    let agent = terminal.agent.ok_or(nobody)?;
    replies.admit()?;
    let shelf = Shelf::questions();
    let text = request.args.remove("text");
    let id = shelf.add(&[text.as_ref().and_then(|text| text.as_str()).unwrap_or_default()]).map_err(|e| e.to_string())?;
    let context = text.and_then(|_| shelf.path(&id, "md").ok());
    let process = caller_and_capyd(stream).and_then(|(caller, capyd)| in_front_of(u32::try_from(caller).ok()?, u32::try_from(capyd).ok()?));
    let question = Question { id: id.clone(), context, agent, started: terminal.started_unix, process };
    show(app, replies, &shelf, &id, Asked { question: Some(question), ..Asked::new(request, session, None) })
}

/// `board`: writes its two parts, which the window reads and shows in a panel.
fn board(app: &tauri::AppHandle, replies: &Replies<Reply>, mut request: Request, session: Option<u64>) -> Result<Reply, String> {
    let mut take = |name: &str| request.args.remove(name).and_then(|value| value.as_str().map(String::from)).filter(|text| !text.trim().is_empty());
    let (text, html) = (take("text"), take("html"));
    let is_update = request.args.get("update").is_some_and(|update| update == true);
    let has_details = ["title", "description", "expires"].iter().any(|name| request.args.contains_key(*name));
    if text.is_none() && html.is_none() && !(is_update && has_details) {
        return Err(if is_update { "nothing to change: give a title, description, expires, text or html" } else { "a board needs text, html or both" }.into());
    }
    let started = started_of(app, session)?;
    if is_update {
        return change_board(app, replies, Asked { started, ..Asked::new(request, session, None) }, text, html);
    }
    replies.admit()?;
    let shelf = Shelf::boards();
    let id = shelf.add(&[text.as_deref().unwrap_or_default(), html.as_deref().unwrap_or_default()]).map_err(|e| e.to_string())?;
    let path = |part: Option<String>, extension| part.and_then(|_| shelf.path(&id, extension).ok());
    let board = Board { id: id.clone(), text: path(text, "md"), html: path(html, "html"), at: None };
    show(app, replies, &shelf, &id, Asked { board: Some(board), started, ..Asked::new(request, session, None) })
}

/// `board --update`: the window tells which board it is, and shows it again once its files changed.
fn change_board(app: &tauri::AppHandle, replies: &Replies<Reply>, asked: Asked, text: Option<String>, html: Option<String>) -> Result<Reply, String> {
    let known = replies.ask(app, "ui-control", asked.clone(), REPLY_TIMEOUT)?;
    if !known.ok {
        return Ok(known);
    }
    let id = known.data["board"].as_str().ok_or(NO_ANSWER)?.to_string();
    let shelf = Shelf::boards();
    let parts: Vec<_> = [("md", &text), ("html", &html)].into_iter().filter_map(|(extension, part)| Some((extension, part.as_deref()?))).collect();
    if !parts.is_empty() {
        shelf.replace(&id, &parts).map_err(|e| match e.kind() {
            ErrorKind::NotFound => "the files of your last board are gone: show a new one without update".to_string(),
            _ => e.to_string(),
        })?;
    }
    let path = |part: Option<String>, extension| part.and_then(|_| shelf.path(&id, extension).ok());
    let board = Board { text: path(text, "md"), html: path(html, "html"), at: known.data["at"].as_u64(), id: id.clone() };
    Ok(replies.send(app, "ui-control", Asked { board: Some(board), ..asked }, REPLY_TIMEOUT)?)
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
        Err(why) => *why == NO_ANSWER,
    }
}

fn started_of(app: &tauri::AppHandle, session: Option<u64>) -> Result<Option<u64>, String> {
    Ok(session.map(|session| terminal_of(app, session)).transpose()?.flatten().map(|terminal| terminal.started_unix))
}

fn terminal_of(app: &tauri::AppHandle, session: u64) -> Result<Option<SessionInfo>, String> {
    let host = app.state::<Arc<HostState>>();
    Ok(cmd::term_list(&host, None)?.into_iter().find(|s| s.id == session && s.alive))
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
    let (caller, capyd) = caller_and_capyd(stream)?;
    control::session_of(caller, capyd)
}

fn caller_and_capyd(stream: &UnixStream) -> Option<(i32, i32)> {
    let daemon = UnixStream::connect(capy_proto::default_socket_path()).ok()?;
    Some((crate::askpass::peer(stream)?.pid, crate::askpass::peer(&daemon)?.pid))
}

/// How long the command line waits for an answer.
fn wait_of(request: &Request) -> Duration {
    match request.command.as_str() {
        "listen" => listen_time(request) + MEMORY_TIMEOUT,
        "report" => MEMORY_TIMEOUT,
        // A change asks the window twice.
        "board" => 2 * REPLY_TIMEOUT + Duration::from_secs(1),
        command if command.starts_with("web-") => WEB_TIMEOUT,
        command if space_memory::COMMANDS.contains(&command) => MEMORY_TIMEOUT,
        _ => REPLY_TIMEOUT + Duration::from_secs(1),
    }
}

/// A write goes on after nobody waits for it: one that is repeated would be there twice.
fn no_answer(command: &str) -> &'static str {
    match command {
        "remember" | "decide" | "task" | "report" => "capy did not answer in time, but it may still save it: look with memory or tasks before you try again",
        "tell" => "capy did not answer in time, but it may still send it: look with messages --all before you try again",
        _ => NO_ANSWER,
    }
}

fn send(request: &Request) -> Reply {
    exchange(request).unwrap_or_else(Reply::refused)
}

fn exchange(request: &Request) -> Result<Reply, String> {
    let stopped = "capy is not running, or this sandbox cannot reach it";
    let mut stream = connect_own().ok_or(stopped)?;
    let _ = stream.set_read_timeout(Some(wait_of(request)));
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
    read.map_err(|_| no_answer(&request.command))?;
    serde_json::from_str(&reply).map_err(|_| "capy did not answer; it may be an older version: restart it".into())
}

fn invite_code() -> Option<String> {
    std::env::var("CAPY_INVITE").ok()
}

/// `capy ui …`. Returns the exit code.
pub fn cli(args: &[String]) -> i32 {
    let (request, json) = match control::parse_args(args, &folder(), std::io::stdin()) {
        Ok(Parsed::Help(text)) => return print(&text, 0),
        Ok(Parsed::Send { request, json }) => (control::with_invite(request, invite_code()), json),
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    if request.command == "listen" {
        return listen(request, json);
    }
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

/// capy is closed, or its window is still loading: it already takes requests, but nobody answers.
fn is_away(answer: &Result<Reply, String>) -> bool {
    answer.as_ref().map_or(true, |reply| !reply.ok && reply.message == NO_ANSWER)
}

/// `capy ui listen`: one request after another, so that a capy that restarts is only a pause. What
/// comes in between is not lost: capy knows what this terminal already heard.
fn listen(mut request: Request, json: bool) -> i32 {
    let is_once = request.args.remove("once").is_some_and(|once| once == true);
    let end = asked_seconds(&request).map(|seconds| Instant::now() + Duration::from_secs(seconds));
    let mut heard_at = None;
    loop {
        let left = end.map_or(LISTEN_SLICE, |end| end.saturating_duration_since(Instant::now()).as_secs().clamp(1, LISTEN_SLICE));
        request.args.insert("seconds".into(), left.into());
        let asked_at = Instant::now();
        let answer = exchange(&request);
        // Cut in its first wait: capy was there. One that is closed or too old answers at once.
        if heard_at.is_none() && asked_at.elapsed() > Duration::from_secs(1) {
            heard_at = Some(Instant::now());
        }
        if is_away(&answer) && heard_at.is_some_and(|at: Instant| at.elapsed() < RESTART_TIME) {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        let reply = answer.unwrap_or_else(Reply::refused);
        if !reply.ok {
            eprintln!("{}", reply.message);
            return 1;
        }
        heard_at = Some(Instant::now());
        let is_quiet = reply.data.get("quiet").is_some();
        let is_over = end.is_some_and(|end| Instant::now() >= end);
        if !is_quiet || (is_over && is_once) {
            let text = if json { serde_json::to_string(&reply).unwrap_or_default() } else { format!("{}\n", reply.message) };
            let mut out = std::io::stdout();
            // Nobody reads it any more.
            if writeln!(out, "{text}").and_then(|()| out.flush()).is_err() {
                return 0;
            }
        }
        if is_over || (is_once && !is_quiet) {
            return 0;
        }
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
    let served = control::mcp::serve(std::io::stdin().lock(), std::io::stdout().lock(), &folder(), |request| {
        send(&control::with_invite(request.clone(), invite_code()))
    });
    i32::from(served.inspect_err(|e| eprintln!("capy mcp: {e}")).is_err())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_window_may_show_keeps_its_files() {
        let shown = |ok| Ok(Reply { ok, message: String::new(), data: serde_json::Value::Null });
        assert!(may_show(&shown(true)) && may_show(&Err(NO_ANSWER)));
        assert!(!may_show(&shown(false)) && !may_show(&Err("too many commands; try again in a second")));
    }

    #[test]
    fn an_empty_list_of_topics_is_not_taken_for_one_that_is_missing() {
        let args = serde_json::json!({ "topics": [], "global-topics": ["api"] });
        let args = args.as_object().unwrap();
        assert!(topics_of(args, "topics").unwrap_err().contains("leave it out"));
        assert_eq!((topics_of(args, "global-topics"), topics_of(args, "other")), (Ok(vec!["api"]), Ok(vec![])));
    }

    #[test]
    fn a_write_without_an_answer_may_be_saved() {
        for command in space_memory::COMMANDS {
            assert_eq!(no_answer(command).contains("it may still"), !matches!(command, "memory" | "tasks" | "messages" | "listen" | "peers" | "invite" | "connect" | "topic"), "{command}");
        }
    }

    #[test]
    fn who_listens_waits_for_a_capy_that_restarts_but_not_after_a_refusal() {
        assert!(is_away(&Err("capy is not running".into())));
        assert!(is_away(&Ok(Reply::refused(NO_ANSWER))));
        assert!(!is_away(&Ok(Reply::refused("too many agents listen at once"))));
    }

    #[test]
    fn a_guest_asks_about_the_terminal_that_invited_it() {
        let guest = Author { terminal: 9, guest: Some("tester".into()), ..Author::default() };
        assert_eq!(asker_terminal(Some(7), None), Some(7));
        assert_eq!(asker_terminal(None, None), None);
        assert_eq!(asker_terminal(Some(7), Some(&guest)), Some(9));
        assert_eq!(asker_terminal(None, Some(&guest)), Some(9));
    }

    #[test]
    fn a_message_has_one_kind_of_target() {
        assert_eq!(target_of(None, None, false), Ok(BusTarget::Space));
        assert_eq!(target_of(Some("api"), None, false), Ok(BusTarget::One("api")));
        assert_eq!(target_of(None, Some("api"), false), Ok(BusTarget::Topic("api")));
        assert_eq!(target_of(None, Some("api"), true), Ok(BusTarget::GlobalTopic("api")));
        assert_eq!(target_of(None, None, true), Ok(BusTarget::Global));
        assert!(target_of(Some("api"), None, true).is_err() && target_of(Some("a"), Some("b"), false).is_err());
    }

    #[test]
    fn who_listens_is_let_go_when_its_client_leaves() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        assert!(!is_gone(&ours));
        drop(theirs);
        assert!(is_gone(&ours));
        let wait = |seconds: Option<u64>| {
            let args = seconds.map(|n| ("seconds".to_string(), n.into())).into_iter().collect();
            Request { v: 1, command: "listen".into(), args, space: None, cwd: None, guest: None }
        };
        assert_eq!(listen_time(&wait(None)), Duration::from_secs(50));
        assert!(wait_of(&Request { command: "board".into(), ..wait(None) }) > 2 * REPLY_TIMEOUT, "a change of a board asks twice");
        assert!(wait_of(&wait(Some(3600))) > Duration::from_secs(3600), "the client outlasts the wait");
    }

    #[test]
    fn the_reply_of_the_window_names_the_memory_only_for_us() {
        let texts = serde_json::json!({ "title": "", "generated": "", "edit": "", "config": "", "more": "", "broken": "", "place": "", "instructions": "", "topics": "", "none": "", "decisions": "", "tasks": "", "sessions": "" });
        let told = |id: &str| Reply { ok: true, message: "reported".into(), data: serde_json::json!({ "terminal": 7, "memory": { "space": { "id": id, "name": "Work", "folder": "/w" }, "texts": texts.clone() } }) };
        let mut reply = told("w1");
        assert!(take_memory(&mut reply).unwrap().is_some());
        assert_eq!(reply.data, serde_json::json!({ "terminal": 7 }));
        assert!(take_memory(&mut reply).unwrap().is_none(), "a report that is not kept");
        assert!(take_memory(&mut told("../x")).is_err());
    }

}
