//! HTTP + WebSocket server for `capy-web`.
//!
//! Serves static assets from `dist_dir` behind a constant-time token cookie and upgrades `/ws`
//! after verifying both the cookie and the `Origin` header. Terminal frames and binary files are
//! sent as binary WebSocket frames `[req_id: u32 LE][payload]` without base64.

use std::collections::HashMap;
use std::io::{self, Cursor, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error as WsError, Message};

use crate::heartbeat::{Beat, Heartbeat, Patience};
use crate::sessions::{sign_in, Credentials, Denied, Leaving, SignedIn};
use crate::auth::{content_type, host_pinned, origin_pinned, resolve_static_path};
use capy_host::{HostState, Reply};

use crate::state::{WebState, WsClientId, WsOut};

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_WS_MESSAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_CONNECTIONS: usize = 128;
const HTTP_IO_TIMEOUT: Duration = Duration::from_secs(5);
const WORKER_THREADS: usize = 16;
const WORKER_QUEUE_CAP: usize = 256;
const ORDERED_QUEUE_CAP: usize = 256;
/// Whole request header, however slowly it trickles in.
const HTTP_HEADER_DEADLINE: Duration = Duration::from_secs(10);
static UPLOADS_IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
const MAX_UPLOADS_IN_FLIGHT: usize = 4;

/// Releases an upload slot however the request ends.
struct UploadSlot;
impl Drop for UploadSlot {
    fn drop(&mut self) {
        UPLOADS_IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A whole upload body (at most MAX_UPLOAD_BYTES), however slowly it arrives.
const UPLOAD_DEADLINE: Duration = Duration::from_secs(120);
/// How often a browser that is in use is written down as seen.
const SEEN_EVERY: Duration = Duration::from_secs(600);
/// Time a new WebSocket has to send its token.
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
/// Messages waiting for a browser that stopped reading (a suspended tab, a frozen tunnel); past
/// this it is disconnected instead of growing without bound. It reconnects on its own.
const MAX_BACKLOG: usize = 8192;
/// Room for the largest file that is read and what was waiting with it: a message that does not fit
/// ends the connection, as if the browser were gone.
const MAX_WRITE_BUFFER_BYTES: usize = capy_rpc::MAX_BINARY_BYTES as usize + 8 * 1024 * 1024;
/// On every HTTP response: the UI must not be framed by another page (another port of
/// 127.0.0.1 counts as the same site) nor have its files sniffed as another type. Without
/// `frame-src`, the board of an agent would reach the network by taking its frame to another
/// address; capy itself only lets the page that draws the diagrams be in a frame.
const SECURITY_HEADERS: &[(&str, &str)] = &[
    ("X-Content-Type-Options", "nosniff"),
    ("Referrer-Policy", "no-referrer"),
    // The desktop's tunnel check: a response with it reached capy-web with no login in front,
    // whatever its status (a 421 from a pinned origin included).
    ("X-Capy-Web", "1"),
];

const NOT_FRAMED: [(&str, &str); 2] = [("X-Frame-Options", "DENY"), ("Content-Security-Policy", "frame-ancestors 'none'; frame-src 'self'")];
/// Of `diagram.html`, whose own policy blocks the network.
const FRAMED_BY_CAPY: [(&str, &str); 2] = [("X-Frame-Options", "SAMEORIGIN"), ("Content-Security-Policy", "frame-ancestors 'self'; frame-src 'none'")];

pub struct ServerConfig {
    pub token: String,
    pub dist_dir: PathBuf,
    pub state: Arc<WebState>,
    pub patience: Patience,
}

pub struct RunningServer {
    pub addr: SocketAddr,
    stop: Arc<AtomicBool>,
}

impl RunningServer {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(self.addr);
    }
}

struct InvokeJob {
    req: IncomingInvoke,
    tx: Sender<WsOut>,
    host: Arc<HostState>,
    /// What a browser left in a queue is not run after it is revoked.
    leaving: Leaving,
}

fn has_to_leave(leaving: &Leaving) -> Option<Denied> {
    leaving.get().copied()
}

/// A `stream` argument arrives as the id of a channel the browser opened (`channels` map); its
/// events go back as `{ type: "chan", id, data }`.
fn open_channel(tx: &Sender<WsOut>, id: &Value) -> Result<capy_host::Channel, String> {
    let id = id.as_u64().ok_or("falta el canal de eventos")?;
    let tx = tx.clone();
    Ok(capy_host::Channel::new(move |data| {
        tx.send(WsOut::Text(json!({ "type": "chan", "id": id, "data": data }).to_string())).is_ok()
    }))
}

fn run_invoke(job: InvokeJob) {
    if has_to_leave(&job.leaving).is_some() {
        return;
    }
    let mut args = if job.req.args.is_null() { json!({}) } else { job.req.args };
    if let Value::Object(map) = &mut args {
        for (name, id) in job.req.channels {
            map.insert(name, json!(id));
        }
    }
    let tx = job.tx.clone();
    match capy_host::dispatch(&job.host, &job.req.cmd, args, &|id| open_channel(&tx, id)) {
        Ok(Reply::Json(value)) => {
            let msg = json!({ "type": "ok", "id": job.req.id, "value": value }).to_string();
            let _ = job.tx.send(WsOut::Text(msg));
        }
        Ok(Reply::Bytes(bytes)) => {
            let _ = job.tx.send(WsOut::Binary(encode_binary_reply(job.req.id, bytes)));
        }
        Err(error) => {
            let msg = json!({ "type": "err", "id": job.req.id, "error": error }).to_string();
            let _ = job.tx.send(WsOut::Text(msg));
        }
    }
}

/// Fixed-size worker pool bounding concurrent `invoke` execution across all WebSocket clients.
struct WorkerPool {
    tx: SyncSender<InvokeJob>,
}

impl WorkerPool {
    fn new(workers: usize, queue_cap: usize) -> Arc<Self> {
        let (tx, rx) = mpsc::sync_channel::<InvokeJob>(queue_cap);
        let rx = Arc::new(Mutex::new(rx));
        for i in 0..workers {
            let rx = Arc::clone(&rx);
            let _ = std::thread::Builder::new()
                .name(format!("capy-web-worker-{i}"))
                .spawn(move || loop {
                    let job = {
                        let guard = rx.lock().unwrap_or_else(|e| e.into_inner());
                        guard.recv()
                    };
                    match job {
                        Ok(job) => run_invoke(job),
                        Err(_) => break,
                    }
                });
        }
        Arc::new(Self { tx })
    }

    fn submit(&self, job: InvokeJob) {
        if let Err(TrySendError::Full(job)) | Err(TrySendError::Disconnected(job)) = self.tx.try_send(job) {
            let msg = json!({ "type": "err", "id": job.req.id, "error": "servidor ocupado, intenta de nuevo" }).to_string();
            let _ = job.tx.send(WsOut::Text(msg));
        }
    }
}

struct ConnGuard(Arc<AtomicUsize>);

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Starts the HTTP/WS server on `bind_addr` in a background thread and returns its bound address.
/// Also with no browser connected: the user may revoke all, and the URL that capy shows has to change.
fn watch_list(state: &Arc<WebState>, stop: &Arc<AtomicBool>) {
    let (state, stop) = (Arc::downgrade(state), Arc::clone(stop));
    std::thread::spawn(move || loop {
        let Some(wait) = state.upgrade().map(|state| state.sessions().check_every()) else { return };
        std::thread::sleep(wait);
        let Some(state) = state.upgrade().filter(|_| !stop.load(Ordering::Relaxed)) else { return };
        state.sessions().check();
    });
}

pub fn start(bind_addr: &str, config: ServerConfig) -> io::Result<RunningServer> {
    let listener = TcpListener::bind(bind_addr)?;
    let addr = listener.local_addr()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);
    config.state.sessions().begin(&config.token);
    let config = Arc::new(config);
    watch_list(&config.state, &stop);
    let pool = WorkerPool::new(WORKER_THREADS, WORKER_QUEUE_CAP);
    let active_conns = Arc::new(AtomicUsize::new(0));
    let next_client = Arc::new(AtomicU64::new(1));

    std::thread::spawn(move || {
        for incoming in listener.incoming() {
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }
            let Ok(mut stream) = incoming else { continue };
            let prev = active_conns.fetch_add(1, Ordering::Relaxed);
            if prev >= MAX_CONNECTIONS {
                active_conns.fetch_sub(1, Ordering::Relaxed);
                let _ = write_http_response(&mut stream, "503 Service Unavailable", &[("Content-Type", "text/plain")], b"too many connections");
                continue;
            }
            let guard = ConnGuard(Arc::clone(&active_conns));
            let cfg = Arc::clone(&config);
            let pool = Arc::clone(&pool);
            let client_id = next_client.fetch_add(1, Ordering::Relaxed);
            let _ = std::thread::Builder::new()
                .name(format!("capy-web-conn-{client_id}"))
                .spawn(move || {
                    let _guard = guard;
                    let _ = handle_connection(stream, cfg, pool, client_id);
                });
        }
    });

    Ok(RunningServer { addr, stop })
}

struct PrefixedStream {
    prefix: Cursor<Vec<u8>>,
    inner: TcpStream,
}

impl Read for PrefixedStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.prefix.read(buf)?;
        if n > 0 {
            return Ok(n);
        }
        self.inner.read(buf)
    }
}

impl Write for PrefixedStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

struct ParsedRequest {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    raw: Vec<u8>,
}

fn read_http_request(stream: &mut TcpStream) -> io::Result<Option<ParsedRequest>> {
    let mut raw = Vec::with_capacity(1024);
    let mut byte = [0u8; 1];
    let started = std::time::Instant::now();
    while raw.len() < MAX_HEADER_BYTES {
        if started.elapsed() > HTTP_HEADER_DEADLINE {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "HTTP header too slow"));
        }
        let n = stream.read(&mut byte)?;
        if n == 0 {
            return Ok(None);
        }
        raw.push(byte[0]);
        if raw.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    if !raw.ends_with(b"\r\n\r\n") {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "HTTP header too large or incomplete"));
    }
    let text = String::from_utf8_lossy(&raw);
    let mut lines = text.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Ok(Some(ParsedRequest { method, target, headers, raw }))
}

fn write_http_response(stream: &mut TcpStream, status: &str, extra_headers: &[(&str, &str)], body: &[u8]) -> io::Result<()> {
    write_framed_response(stream, status, NOT_FRAMED, extra_headers, body)
}

fn write_framed_response(stream: &mut TcpStream, status: &str, framing: [(&str, &str); 2], extra_headers: &[(&str, &str)], body: &[u8]) -> io::Result<()> {
    let mut resp = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    for (k, v) in SECURITY_HEADERS.iter().chain(&framing).chain(extra_headers) {
        resp.push_str(&format!("{k}: {v}\r\n"));
    }
    resp.push_str("\r\n");
    stream.write_all(resp.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// `POST /capy-upload/<key>?name=<file>` with the raw bytes as the body: the key is only handed
/// out in the authenticated hello, the request must come from this page (`Origin` = `Host`, so
/// another local site cannot post with a leaked key), and the body is capped and read with a
/// deadline.
fn handle_upload(stream: &mut TcpStream, req: &ParsedRequest, key: &str, cfg: &ServerConfig) -> io::Result<()> {
    let text = |stream: &mut TcpStream, status: &str, body: &str| write_http_response(stream, status, &[("Content-Type", "text/plain; charset=utf-8")], body.as_bytes());
    if !origin_pinned(req.headers.get("origin").map(String::as_str), req.headers.get("host").map(String::as_str), cfg.state.origin().as_deref()) {
        return text(stream, "403 Forbidden", "forbidden origin");
    }
    if !cfg.state.upload_key_ok(key) {
        return text(stream, "404 Not Found", "not found");
    }
    let Some(len) = req.headers.get("content-length").and_then(|v| v.trim().parse::<usize>().ok()) else {
        return text(stream, "411 Length Required", "length required");
    };
    if len > capy_core::paste::MAX_UPLOAD_BYTES {
        return text(stream, "413 Payload Too Large", &format!("el archivo supera {} MB", capy_core::paste::MAX_UPLOAD_BYTES / (1024 * 1024)));
    }
    // A few at a time: each holds its body in memory until it is written.
    let in_flight = UPLOADS_IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
    let _slot = UploadSlot;
    if in_flight >= MAX_UPLOADS_IN_FLIGHT {
        return text(stream, "429 Too Many Requests", "too many uploads");
    }
    let name = req.target.split_once('?').and_then(|(_, q)| q.split('&').find_map(|kv| kv.strip_prefix("name="))).map(capy_host::plugins::percent_decode).unwrap_or_default();
    let mut body = vec![0u8; len];
    let started = std::time::Instant::now();
    let mut read = 0;
    while read < len {
        if started.elapsed() > UPLOAD_DEADLINE {
            return text(stream, "408 Request Timeout", "upload too slow");
        }
        match stream.read(&mut body[read..]) {
            Ok(0) => return Ok(()),
            Ok(n) => read += n,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::TimedOut => continue,
            Err(e) => return Err(e),
        }
    }
    match cfg.state.upload(key, &name, body) {
        None => text(stream, "404 Not Found", "not found"),
        Some(Err(e)) => text(stream, "400 Bad Request", &e),
        Some(Ok(path)) => write_http_response(stream, "200 OK", &[("Content-Type", "application/json"), ("Cache-Control", "no-store")], json!({ "path": path }).to_string().as_bytes()),
    }
}

fn handle_connection(mut stream: TcpStream, cfg: Arc<ServerConfig>, pool: Arc<WorkerPool>, client_id: WsClientId) -> io::Result<()> {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(HTTP_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(HTTP_IO_TIMEOUT));

    let Some(req) = read_http_request(&mut stream)? else {
        return Ok(());
    };

    let path_only = req.target.split('?').next().unwrap_or("/");
    // Before the origin checks: a medium chosen after them is one this connection must not outlive.
    let generation = cfg.state.origin_generation();
    // Only the medium the user chose: through any other, not even the page.
    if !host_pinned(req.headers.get("host").map(String::as_str), cfg.state.origin().as_deref()) {
        return write_http_response(&mut stream, "421 Misdirected Request", &[("Content-Type", "text/plain")], b"misdirected request");
    }
    if req.method == "POST" {
        if let Some(key) = path_only.strip_prefix("/capy-upload/") {
            return handle_upload(&mut stream, &req, key, &cfg);
        }
    }
    if req.method != "GET" {
        return write_http_response(&mut stream, "405 Method Not Allowed", &[("Content-Type", "text/plain")], b"method not allowed");
    }

    let is_upgrade = req
        .headers
        .get("upgrade")
        .is_some_and(|u| u.eq_ignore_ascii_case("websocket"));

    // The page and its files are public (the same bundle as the release); what needs the token
    // is the WebSocket, which gets it in its first message (see `authenticate`). Never a cookie:
    // browsers send a 127.0.0.1 cookie to every port, so any local server could replay it.
    if is_upgrade && path_only == "/ws" {
        let origin = req.headers.get("origin").map(String::as_str);
        let host = req.headers.get("host").map(String::as_str);
        if !origin_pinned(origin, host, cfg.state.origin().as_deref()) {
            return write_http_response(&mut stream, "403 Forbidden", &[("Content-Type", "text/plain")], b"forbidden origin");
        }
        let origin = origin.unwrap_or_default().to_owned();
        return handle_websocket(stream, req.raw, cfg, pool, client_id, generation, &origin);
    }

    if let Some(rest) = path_only.strip_prefix("/capy-plugin/") {
        let mut parts = rest.splitn(3, '/');
        let (key, id, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let query = req.target.split_once('?').map(|(_, q)| q);
        let Some(asset) = cfg.state.plugin_asset(key, id, path, query) else {
            return write_http_response(&mut stream, "404 Not Found", &[("Content-Type", "text/plain")], b"not found");
        };
        let status = match asset.status {
            200 => "200 OK",
            403 => "403 Forbidden",
            _ => "404 Not Found",
        };
        // An SVG opened as a page would run its scripts in the UI's origin: never let it.
        let mut headers = vec![("Content-Type", asset.mime), ("Cache-Control", asset.cache)];
        if asset.mime == "image/svg+xml" {
            headers.push(("Content-Security-Policy", "sandbox"));
        }
        return write_http_response(&mut stream, status, &headers, &asset.body);
    }

    let Some(file_path) = resolve_static_path(&cfg.dist_dir, &req.target) else {
        return write_http_response(&mut stream, "404 Not Found", &[("Content-Type", "text/plain")], b"not found");
    };
    let bytes = match std::fs::read(&file_path) {
        Ok(b) => b,
        Err(_) => return write_http_response(&mut stream, "404 Not Found", &[("Content-Type", "text/plain")], b"not found"),
    };
    let mime = content_type(&file_path);
    // The names of the others change with what they have.
    let is_entry = ["index.html", "offline.html", "sw.js", "manifest.webmanifest"].iter().any(|name| file_path.ends_with(name));
    let cache = if is_entry { "no-cache" } else { "public, max-age=3600" };
    let framing = if file_path.ends_with("diagram.html") { FRAMED_BY_CAPY } else { NOT_FRAMED };
    write_framed_response(&mut stream, "200 OK", framing, &[("Content-Type", mime), ("Cache-Control", cache)], &bytes)
}

#[derive(Deserialize)]
struct IncomingInvoke {
    #[serde(rename = "type")]
    kind: String,
    id: u32,
    cmd: String,
    #[serde(default)]
    args: Value,
    #[serde(default)]
    channels: HashMap<String, u64>,
}

/// Pipe-backed wakeup notifier with `O_CLOEXEC | O_NONBLOCK` so the WebSocket loop sleeps in
/// `poll()` with zero idle CPU and never leaks FDs to spawned child processes.
struct Wakeup {
    read_fd: i32,
    write_fd: i32,
}

impl Wakeup {
    fn new() -> io::Result<Self> {
        let mut fds = [0i32; 2];
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { read_fd: fds[0], write_fd: fds[1] })
    }

    fn wake(&self) {
        let b = [1u8; 1];
        unsafe {
            libc::write(self.write_fd, b.as_ptr().cast(), 1);
        }
    }

    fn drain(&self) {
        let mut buf = [0u8; 64];
        loop {
            let n = unsafe { libc::read(self.read_fd, buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                break;
            }
        }
    }
}

impl Drop for Wakeup {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.read_fd);
            libc::close(self.write_fd);
        }
    }
}

/// Wraps an `mpsc::Sender<WsOut>` to wake the WebSocket `poll()` loop whenever a message is queued.
/// Counts what is waiting in `backlog`; past [`MAX_BACKLOG`] it stops relaying, which the loop
/// sees as a dead client.
fn start_relay(raw_rx: Receiver<WsOut>, wake: Arc<Wakeup>, backlog: Arc<AtomicUsize>) -> Receiver<WsOut> {
    let (out_tx, out_rx) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(msg) = raw_rx.recv() {
            if backlog.fetch_add(1, Ordering::Relaxed) >= MAX_BACKLOG || out_tx.send(msg).is_err() {
                break;
            }
            wake.wake();
        }
        wake.wake();
    });
    out_rx
}

/// The first message says who it is (see [`Credentials`]).
fn authenticate<S: Read + Write>(ws: &mut tungstenite::WebSocket<S>, cfg: &ServerConfig, origin: &str) -> Result<SignedIn, Denied> {
    let Ok(Message::Text(text)) = ws.read() else { return Err(Denied::Token) };
    let sent = serde_json::from_str::<Credentials>(&text).ok().filter(|sent| sent.kind == "auth").ok_or(Denied::Token)?;
    sign_in(&cfg.state, origin, sent)
}

fn encode_binary_reply(id: u32, payload: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + payload.len());
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&payload);
    out
}

/// Where a call waits for its turn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Turn {
    /// In the order sent (D42 `ordered`).
    Ordered,
    /// The same for the browser panels, whose pipe may be full: a terminal does not wait for it.
    Panels,
    /// What may take seconds, like opening a browser, which must not hold what the user types.
    Waiting,
    Any,
}

fn turn_of(cmd: &str) -> Turn {
    match capy_host::REGISTRY.iter().find(|c| c.name == cmd) {
        Some(c) if c.waits => Turn::Waiting,
        Some(c) if c.ordered && cmd.starts_with("browser_") => Turn::Panels,
        Some(c) if c.ordered => Turn::Ordered,
        _ => Turn::Any,
    }
}

/// The queues of one browser, each with its thread.
struct Turns {
    ordered: SyncSender<InvokeJob>,
    panels: SyncSender<InvokeJob>,
    waiting: SyncSender<InvokeJob>,
}

/// Runs one client's `ordered` calls in order. Joining the handle after dropping the sender
/// waits for the calls still queued, so none (a `plugin_watch`, say) runs after the client left.
fn start_ordered_worker<J: Send + 'static>(client_id: WsClientId, run: impl Fn(J) + Send + 'static) -> io::Result<(SyncSender<J>, std::thread::JoinHandle<()>)> {
    let (tx, rx) = mpsc::sync_channel::<J>(ORDERED_QUEUE_CAP);
    let handle = std::thread::Builder::new().name(format!("capy-web-ordered-{client_id}")).spawn(move || {
        while let Ok(job) = rx.recv() {
            run(job);
        }
    })?;
    Ok((tx, handle))
}

fn handle_websocket(
    stream: TcpStream,
    raw_header: Vec<u8>,
    cfg: Arc<ServerConfig>,
    pool: Arc<WorkerPool>,
    client_id: WsClientId,
    generation: u64,
    origin: &str,
) -> io::Result<()> {
    let ws_fd = stream.as_raw_fd();
    let prefixed = PrefixedStream { prefix: Cursor::new(raw_header), inner: stream };
    let ws_cfg = WebSocketConfig {
        max_message_size: Some(MAX_WS_MESSAGE_BYTES),
        max_frame_size: Some(MAX_WS_MESSAGE_BYTES),
        max_write_buffer_size: MAX_WRITE_BUFFER_BYTES,
        ..Default::default()
    };

    let mut ws = match tungstenite::accept_with_config(prefixed, Some(ws_cfg)) {
        Ok(ws) => ws,
        Err(_) => return Ok(()),
    };
    let _ = ws.get_mut().inner.set_read_timeout(Some(AUTH_TIMEOUT));
    let signed = match authenticate(&mut ws, &cfg, origin) {
        Ok(signed) => signed,
        Err(denied) => {
            let _ = ws.send(Message::Text(denied.message()));
            let _ = ws.close(None);
            let _ = ws.flush();
            return Ok(());
        }
    };
    if cfg.state.origin_generation() != generation {
        // Its page never learns the token.
        if let Some(device) = signed.device.as_deref().filter(|_| signed.is_new) {
            let _ = cfg.state.sessions().devices.revoke(device);
        }
        let _ = ws.close(None);
        let _ = ws.flush();
        return Ok(());
    }
    let _ = ws.get_mut().inner.set_read_timeout(None);
    let _ = ws.get_mut().inner.set_write_timeout(None);
    ws.get_mut().inner.set_nonblocking(true)?;

    let wake = Arc::new(Wakeup::new()?);
    let (tx, raw_rx) = mpsc::channel::<WsOut>();
    let backlog = Arc::new(AtomicUsize::new(0));
    let rx = start_relay(raw_rx, Arc::clone(&wake), Arc::clone(&backlog));
    let (ordered_tx, ordered_worker) = start_ordered_worker(client_id, run_invoke)?;
    // Nobody is there to see the page that a queued call would open.
    let gone = Arc::new(AtomicBool::new(false));
    let run_if_there = |gone: Arc<AtomicBool>| move |job: InvokeJob| if !gone.load(Ordering::SeqCst) { run_invoke(job) };
    let (panels_tx, panels_worker) = start_ordered_worker(client_id, run_if_there(gone.clone()))?;
    let (waiting_tx, waiting_worker) = start_ordered_worker(client_id, run_if_there(gone.clone()))?;
    let turns = Turns { ordered: ordered_tx, panels: panels_tx, waiting: waiting_tx };

    let host = cfg.state.connect(client_id, tx.clone(), &signed);
    let leaving = cfg.state.sessions().add(client_id, &signed, tx.clone());
    let mut checked = Instant::now();
    let mut used = Instant::now();
    let mut heart = Heartbeat::new(Instant::now(), cfg.patience);

    let mut alive = true;
    let mut need_flush = false;

    while alive {
        // Before anything else, also if the browser does not read what it is sent.
        if checked.elapsed() >= cfg.state.sessions().check_every() {
            checked = Instant::now();
            cfg.state.sessions().check();
        }
        if let Some(why) = has_to_leave(&leaving) {
            let _ = ws.write(Message::Text(why.message()));
            let _ = ws.close(None);
            let _ = ws.flush();
            break;
        }
        if backlog.load(Ordering::Relaxed) > MAX_BACKLOG || cfg.state.origin_generation() != generation {
            break;
        }
        // First: what came while it was full was already told, and nothing would tell it again.
        if need_flush && !flush(&mut ws, &mut need_flush) {
            break;
        }
        // 1. Drain outgoing messages; tungstenite buffers frames internally, so WouldBlock during
        //    write/flush means we just wait for POLLOUT and retry flush().
        if !need_flush {
            let mut wrote_any = false;
            while alive {
                let out = match rx.try_recv() {
                    Ok(out) => out,
                    Err(mpsc::TryRecvError::Empty) => break,
                    // The relay gave up: too much waiting for this browser.
                    Err(mpsc::TryRecvError::Disconnected) => {
                        alive = false;
                        break;
                    }
                };
                backlog.fetch_sub(1, Ordering::Relaxed);
                let msg = match out {
                    WsOut::Text(s) => Message::Text(s),
                    WsOut::Binary(b) => Message::Binary(b),
                };
                match ws.write(msg) {
                    Ok(()) => wrote_any = true,
                    Err(e) if is_would_block(&e) => {
                        wrote_any = true;
                        break;
                    }
                    Err(_) => {
                        alive = false;
                        break;
                    }
                }
            }
            if wrote_any {
                need_flush = true;
            }
        }
        if !alive {
            break;
        }
        // Before the heartbeat: what it took at once is not something still to take.
        if need_flush && !flush(&mut ws, &mut need_flush) {
            break;
        }
        let quiet = match heart.beat(Instant::now(), need_flush) {
            Beat::Gone => break,
            Beat::Ask => {
                need_flush = true;
                match ws.write(Message::Ping(vec![].into())) {
                    Err(e) if !is_would_block(&e) => break,
                    _ => continue,
                }
            }
            Beat::Wait(left) => left,
        };

        // 2. Drain all incoming WebSocket messages without blocking.
        loop {
            let read = ws.read();
            // It may arrive after the last `poll`, which then does not tell it.
            if read.is_ok() {
                heart.hear(Instant::now());
            }
            if read.is_ok() {
                cfg.state.sessions().check();
                if has_to_leave(&leaving).is_some() {
                    break;
                }
            }
            match read {
                Ok(Message::Text(text)) => {
                    if let Some(device) = signed.device.as_deref().filter(|_| used.elapsed() > SEEN_EVERY) {
                        used = Instant::now();
                        let _ = cfg.state.sessions().devices.touch(device);
                    }
                    route_invoke(text, &tx, &turns, &pool, &host, &leaving);
                }
                Ok(Message::Ping(_)) => {
                    // tungstenite automatically queues the Pong frame; flush it on next iteration.
                    need_flush = true;
                }
                Ok(Message::Close(_)) => {
                    alive = false;
                    break;
                }
                Ok(_) => {}
                Err(WsError::Io(ref e)) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    alive = false;
                    break;
                }
            }
        }
        if !alive {
            break;
        }
        // Nothing else would wake the loop to say it and close.
        if has_to_leave(&leaving).is_some() {
            continue;
        }

        // 3. Sleep until socket readable (or writable if flush is pending) or an outgoing message arrives.
        let ws_events = if need_flush { libc::POLLIN | libc::POLLOUT } else { libc::POLLIN };
        let mut fds = [
            libc::pollfd { fd: ws_fd, events: ws_events, revents: 0 },
            libc::pollfd { fd: wake.read_fd, events: libc::POLLIN, revents: 0 },
        ];
        // One more, or it would wake just before the time and turn around for nothing.
        let wait = quiet.min(cfg.state.sessions().check_every().saturating_sub(checked.elapsed()));
        let wait = wait.as_millis() as libc::c_int + 1;
        let rc = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, wait) };
        if rc < 0 {
            let err = io::Error::last_os_error();
            if err.kind() != io::ErrorKind::Interrupted {
                break;
            }
        }
        if (fds[0].revents & libc::POLLIN) != 0 {
            heart.hear(Instant::now());
        }
        // The buffer was full, and there is room again only because the other side took something.
        if (fds[0].revents & libc::POLLOUT) != 0 {
            heart.took(Instant::now());
        }
        if (fds[1].revents & libc::POLLIN) != 0 {
            wake.drain();
        }
    }

    gone.store(true, Ordering::SeqCst);
    drop(turns);
    for worker in [ordered_worker, panels_worker, waiting_worker] {
        let _ = worker.join();
    }
    cfg.state.sessions().remove(client_id);
    cfg.state.disconnect(client_id, &host);
    Ok(())
}

/// Sends what is waiting, as far as it is taken. False: the connection is broken.
fn flush<S: Read + Write>(ws: &mut tungstenite::WebSocket<S>, need_flush: &mut bool) -> bool {
    match ws.flush() {
        Ok(()) => *need_flush = false,
        Err(e) if is_would_block(&e) => {}
        Err(_) => return false,
    }
    true
}

fn is_would_block(err: &WsError) -> bool {
    matches!(err, WsError::Io(e) if e.kind() == io::ErrorKind::WouldBlock)
}

fn route_invoke(text: String, tx: &Sender<WsOut>, turns: &Turns, pool: &Arc<WorkerPool>, host: &Arc<HostState>, leaving: &Leaving) {
    let Ok(req) = serde_json::from_str::<IncomingInvoke>(&text) else {
        return;
    };
    if req.kind != "invoke" {
        return;
    }
    let turn = turn_of(&req.cmd);
    let job = InvokeJob { req, tx: tx.clone(), host: Arc::clone(host), leaving: leaving.clone() };
    let queue = match turn {
        Turn::Ordered => &turns.ordered,
        Turn::Panels => &turns.panels,
        Turn::Waiting => &turns.waiting,
        Turn::Any => return pool.submit(job),
    };
    if let Err(TrySendError::Full(job)) | Err(TrySendError::Disconnected(job)) = queue.try_send(job) {
        let msg = json!({ "type": "err", "id": job.req.id, "error": "cola de entrada saturada" }).to_string();
        let _ = job.tx.send(WsOut::Text(msg));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_takes_seconds_does_not_hold_what_the_user_types() {
        assert_eq!(["term_input", "browser_input", "browser_navigate", "browser_open", "browser_go", "browser_frame", "fs_list", "nothing"].map(turn_of),
            [Turn::Ordered, Turn::Panels, Turn::Panels, Turn::Waiting, Turn::Waiting, Turn::Any, Turn::Any, Turn::Any]);
    }

    #[test]
    fn the_ordered_worker_finishes_queued_calls_before_its_client_is_let_go() {
        let done = Arc::new(Mutex::new(Vec::new()));
        let seen = done.clone();
        let (tx, worker) = start_ordered_worker(1, move |n: u32| {
            std::thread::sleep(Duration::from_millis(20));
            seen.lock().unwrap().push(n);
        })
        .unwrap();
        for n in 0..3 {
            tx.send(n).unwrap();
        }
        drop(tx);
        worker.join().unwrap();
        assert_eq!(*done.lock().unwrap(), vec![0, 1, 2], "disconnect must come after every queued call");
    }
}
