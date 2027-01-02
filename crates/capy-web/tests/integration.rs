//! Integration tests for `capy-web`: HTTP token/cookie auth, Origin validation on WebSocket
//! upgrade, path traversal protection, file IO, and real `capyd` terminal binary frames.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use capy_web::heartbeat::Patience;
use capy_web::state::WebState;
use capy_web::server::{self, RunningServer, ServerConfig};
use serde_json::{json, Value};
use tungstenite::http::Request;
use tungstenite::Message;

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("{prefix}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct TestDaemon {
    child: Child,
    socket: PathBuf,
}

impl TestDaemon {
    fn start(dir: &Path) -> Self {
        let socket = dir.join("capyd.sock");
        let state_dir = dir.join("terminals");
        // In the profile folder this test was built in (the nearest ancestor holding `build/`,
        // wherever cargo put the test under it), never a stale one further up.
        // Prerequisite: `cargo build -p capyd` (see .docs/testing.md).
        let exe = std::env::current_exe().unwrap();
        let profile = exe.ancestors().find(|d| d.join("build").is_dir()).expect("profile folder");
        let bin = profile.join("capyd");
        assert!(bin.is_file(), "capyd not built: run cargo build -p capyd");
        let child = Command::new(&bin)
            .args([
                "--socket",
                socket.to_str().unwrap(),
                "--state-dir",
                state_dir.to_str().unwrap(),
                "--idle-exit-secs",
                "30",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|e| panic!("failed to spawn {}: {e}", bin.display()));

        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if socket.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(socket.exists(), "capyd socket did not appear");
        Self { child, socket }
    }
}

impl Drop for TestDaemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn http_raw(addr: std::net::SocketAddr, req: &str) -> String {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out
}

fn start_server(tmp: &Path, socket: PathBuf, token: &str) -> RunningServer {
    let dist = tmp.join("dist");
    fs::create_dir_all(&dist).unwrap();
    fs::write(dist.join("index.html"), "<!doctype html><title>capy</title>").unwrap();
    fs::write(dist.join("diagram.html"), "diagram").unwrap();
    let state = WebState::new(socket, tmp.join("config"), tmp.join("state"));
    server::start("127.0.0.1:0", ServerConfig { token: token.into(), dist_dir: dist, state, patience: Default::default() }).unwrap()
}

/// Opens `/ws` like the UI: same-origin, then the token as the first message.
fn connect_ws(addr: std::net::SocketAddr, token: &str) -> tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>> {
    let host = addr.to_string();
    let req = Request::builder()
        .uri(format!("ws://{host}/ws"))
        .header("Host", &host)
        .header("Origin", format!("http://{host}"))
        .header("Connection", "Upgrade")
        .header("Upgrade", "websocket")
        .header("Sec-WebSocket-Version", "13")
        .header("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ==")
        .body(())
        .unwrap();
    let (mut ws, _) = tungstenite::connect(req).expect("WS connect failed");
    if let tungstenite::stream::MaybeTlsStream::Plain(stream) = ws.get_mut() {
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    }
    // An empty token leaves the first message to the caller (one-time codes).
    if !token.is_empty() {
        ws.send(Message::Text(json!({ "type": "auth", "token": token }).to_string())).unwrap();
    }
    ws
}

fn next_json(ws: &mut tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>) -> Value {
    loop {
        if let Message::Text(text) = ws.read().unwrap() {
            return serde_json::from_str(&text).unwrap();
        }
    }
}

#[test]
fn http_is_public_and_the_websocket_needs_the_token_and_same_origin() {
    let tmp = TempDir::new("capy-web-auth");
    let token = "test-secret-token-1234";
    let srv = start_server(tmp.path(), tmp.path().join("unused.sock"), token);
    let host = srv.addr.to_string();

    // The page is the public bundle: no cookie is set or needed, and it cannot be framed.
    let r = http_raw(srv.addr, &format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n"));
    assert!(r.starts_with("HTTP/1.1 200"), "expected 200, got: {r}");
    assert!(r.contains("<title>capy</title>"));
    assert!(!r.contains("Set-Cookie"), "no cookie: browsers share 127.0.0.1 cookies across ports: {r}");
    assert!(r.contains("X-Frame-Options: DENY") && r.contains("frame-ancestors 'none'; frame-src 'self'") && r.contains("X-Content-Type-Options: nosniff"), "{r}");

    // Only capy puts the page that draws its diagrams in a frame.
    let r = http_raw(srv.addr, &format!("GET /diagram.html HTTP/1.1\r\nHost: {host}\r\n\r\n"));
    assert!(r.contains("X-Frame-Options: SAMEORIGIN") && r.contains("frame-ancestors 'self'; frame-src 'none'") && !r.contains("DENY"), "{r}");

    // Path traversal blocked
    let r = http_raw(srv.addr, &format!("GET /../etc/passwd HTTP/1.1\r\nHost: {host}\r\n\r\n"));
    assert!(r.starts_with("HTTP/1.1 404"), "expected 404, got: {r}");

    // WebSocket upgrade with foreign Origin → 403
    let r = http_raw(
        srv.addr,
        &format!(
            "GET /ws HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\
             Origin: http://evil.example\r\n\r\n"
        ),
    );
    assert!(r.starts_with("HTTP/1.1 403"), "expected 403, got: {r}");

    // A wrong token is denied and nothing else is sent.
    let mut ws = connect_ws(srv.addr, "wrong-token-wrong-token");
    assert_eq!(next_json(&mut ws)["type"], "denied");

    // The right one gets the hello first, with where plugin files are served.
    let mut ws = connect_ws(srv.addr, token);
    let hello = next_json(&mut ws);
    assert_eq!(hello["type"], "hello");
    assert_eq!(hello["features"]["plugins"], true);
    assert_eq!(hello["features"]["agentPanels"], true);
    let base = hello["pluginBase"].as_str().unwrap().to_owned();

    // Plugin files only under this run's key, and never outside the plugin's folder.
    let get = |path: &str| http_raw(srv.addr, &format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n"));
    let r = get(&format!("{base}/system-monitor/plugin.json"));
    assert!(r.starts_with("HTTP/1.1 200") && r.contains("\"id\""), "{r}");
    assert!(get("/capy-plugin/wrong-key/system-monitor/plugin.json").starts_with("HTTP/1.1 404"));
    assert!(get(&format!("{base}/system-monitor/..%2F..%2Fplugins.json")).starts_with("HTTP/1.1 403"));

    // Uploads for agents: only with this run's key, only from this page, capped.
    let upload = hello["uploadUrl"].as_str().unwrap().to_owned();
    let post = |path: &str, origin: &str, body: &str, len: usize| {
        http_raw(srv.addr, &format!("POST {path} HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nContent-Length: {len}\r\n\r\n{body}"))
    };
    let same = format!("http://{host}");
    let r = post(&format!("{upload}?name=..%2Fnota%20QA.txt"), &same, "hola", 4);
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    let path = serde_json::from_str::<Value>(r.split("\r\n\r\n").nth(1).unwrap()).unwrap()["path"].as_str().unwrap().to_owned();
    assert!(path.ends_with("/assets/nota_QA.txt"), "{path}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "hola");
    let _ = fs::remove_dir_all(Path::new(&path).parent().unwrap().parent().unwrap());
    assert!(post("/capy-upload/wrong-key?name=a.txt", &same, "hola", 4).starts_with("HTTP/1.1 404"));
    assert!(post("/capy-upload/wrong-key?name=a.txt", &same, "", 20 * 1024 * 1024).starts_with("HTTP/1.1 404"), "the key is checked before any body is read");
    assert!(post(&format!("{upload}?name=a.txt"), "http://evil.example", "hola", 4).starts_with("HTTP/1.1 403"));
    assert!(post(&format!("{upload}?name=a.txt"), &same, "", 64 * 1024 * 1024).starts_with("HTTP/1.1 413"));
    srv.stop();
}

#[test]
fn websocket_file_io_and_binary_terminal_frame() {
    let tmp = TempDir::new("capy-web-e2e");
    let daemon = TestDaemon::start(tmp.path());
    let token = "e2e-secret-token-5678";
    let srv = start_server(tmp.path(), daemon.socket.clone(), token);
    let mut ws = connect_ws(srv.addr, token);

    // 0. The server introduces itself: protocol version and what it offers.
    let hello: Value = serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(hello["type"], "hello");
    assert_eq!(hello["webProtocolVersion"], 1);
    assert_eq!(hello["features"]["ssh"], false);

    // 1. Versioned file write + read
    let file_path = tmp.path().join("hello.txt");
    ws.send(Message::Text(
        json!({
            "type": "invoke",
            "id": 1,
            "cmd": "file_write",
            "args": { "path": file_path.to_str().unwrap(), "text": "hola mundo\n", "expected": null, "force": true }
        })
        .to_string(),
    ))
    .unwrap();
    let reply: Value = serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(reply["type"], "ok");
    assert_eq!(reply["id"], 1);

    ws.send(Message::Text(
        json!({ "type": "invoke", "id": 2, "cmd": "file_read", "args": { "path": file_path.to_str().unwrap() } }).to_string(),
    ))
    .unwrap();
    let reply: Value = serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(reply["type"], "ok");
    assert_eq!(reply["value"]["text"], "hola mundo\n");

    // 2. Spawn a terminal against real capyd and pull a binary frame
    ws.send(Message::Text(
        json!({
            "type": "invoke",
            "id": 3,
            "cmd": "term_spawn",
            "args": { "cols": 80, "rows": 24, "argv": ["/bin/sh", "-c", "printf 'CAPY_WEB_OK'; sleep 2"] },
            "channels": { "events": 100 }
        })
        .to_string(),
    ))
    .unwrap();

    let mut session_id = None;
    let mut got_dirty = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && (session_id.is_none() || !got_dirty) {
        let msg: Value = serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
        if msg["type"] == "ok" && msg["id"] == 3 {
            session_id = msg["value"]["id"].as_u64();
        } else if msg["type"] == "chan" && msg["id"] == 100 && msg["data"]["kind"] == "dirty" {
            got_dirty = true;
        }
    }
    let sid = session_id.expect("term_spawn did not return session id");
    assert!(got_dirty, "did not receive dirty event on channel");

    // 3. Request frame and assert it arrives as a binary WS frame `[id: u32 LE][capy-term frame]`
    ws.send(Message::Text(
        json!({ "type": "invoke", "id": 4, "cmd": "term_frame", "args": { "id": sid, "full": true } }).to_string(),
    ))
    .unwrap();

    let mut frame_bytes: Option<Vec<u8>> = None;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && frame_bytes.is_none() {
        match ws.read().unwrap() {
            Message::Binary(bin) => {
                assert!(bin.len() >= 24, "binary reply too short: {}", bin.len());
                let req_id = u32::from_le_bytes(bin[0..4].try_into().unwrap());
                if req_id == 4 {
                    frame_bytes = Some(bin[4..].to_vec());
                }
            }
            Message::Text(_) => {}
            other => panic!("unexpected WS message: {other:?}"),
        }
    }
    let frame = frame_bytes.expect("did not receive binary frame reply");
    assert!(frame.len() >= 20, "capy-term frame header must be at least 20 bytes");

    // 4. Shared commands of every area answer through the same dispatcher (D42).
    for (id, cmd, args) in [
        (10, "git_status", json!({ "dir": tmp.path().to_str().unwrap() })),
        (11, "fs_list", json!({ "path": tmp.path().to_str().unwrap() })),
        (12, "app_info", json!({})),
        (13, "space_state_list", json!({})),
    ] {
        ws.send(Message::Text(json!({ "type": "invoke", "id": id, "cmd": cmd, "args": args }).to_string())).unwrap();
        let reply = loop {
            if let Message::Text(text) = ws.read().unwrap() {
                let msg: Value = serde_json::from_str(&text).unwrap();
                if msg["id"] == id && msg["type"] != "chan" {
                    break msg;
                }
            }
        };
        assert_eq!(reply["type"], "ok", "{cmd}: {reply}");
    }

    // 5. A desktop-only command is not served.
    ws.send(Message::Text(json!({ "type": "invoke", "id": 20, "cmd": "ssh_connect", "args": { "host": "x" } }).to_string())).unwrap();
    let reply = loop {
        if let Message::Text(text) = ws.read().unwrap() {
            let msg: Value = serde_json::from_str(&text).unwrap();
            if msg["id"] == 20 && msg["type"] != "chan" {
                break msg;
            }
        }
    };
    assert_eq!(reply["type"], "err");

    // Clean up session
    ws.send(Message::Text(
        json!({ "type": "invoke", "id": 5, "cmd": "term_kill", "args": { "id": sid } }).to_string(),
    ))
    .unwrap();
    let _ = ws.close(None);
    srv.stop();
}

#[test]
fn concurrent_first_calls_share_one_daemon_connection() {
    let tmp = TempDir::new("capy-web-race");
    let daemon = TestDaemon::start(tmp.path());
    let token = "race-secret-token-0000";
    let srv = start_server(tmp.path(), daemon.socket.clone(), token);
    let mut ws = connect_ws(srv.addr, token);
    let _hello = ws.read().unwrap();
    // The worker pool runs these at once, each the first to need the daemon.
    for id in 1..=8 {
        ws.send(Message::Text(json!({ "type": "invoke", "id": id, "cmd": "term_list", "args": {} }).to_string())).unwrap();
    }
    let mut ok = 0;
    while ok < 8 {
        let msg: Value = serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
        assert_eq!(msg["type"], "ok", "{msg}");
        ok += 1;
    }
    let _ = ws.close(None);
    srv.stop();
}

#[test]
fn a_one_time_code_signs_in_once_and_always_links_who_brings_it() {
    let tmp = TempDir::new("capy-web-otk");
    let token = "otk-secret-token-00000000";
    let dist = tmp.path().join("dist");
    fs::create_dir_all(&dist).unwrap();
    fs::write(dist.join("index.html"), "<title>capy</title>").unwrap();
    let state = WebState::new(tmp.path().join("unused.sock"), tmp.path().join("config"), tmp.path().join("state"));
    let code = "a".repeat(32);
    assert!(state.add_otk(&code));
    assert!(!state.add_otk("short"), "only long random codes");
    let srv = server::start("127.0.0.1:0", ServerConfig { token: token.into(), dist_dir: dist, state, patience: Default::default() }).unwrap();
    let otk_ws = || {
        let mut ws = connect_ws(srv.addr, "");
        ws.send(Message::Text(json!({ "type": "auth", "otk": code }).to_string())).unwrap();
        next_json(&mut ws)
    };
    let hello = otk_ws();
    assert_eq!(hello["type"], "hello");
    assert!(hello["device"]["token"].is_string() && hello.get("token").is_none(), "it never gets the token that opens everything: {hello}");
    assert_eq!(capy_core::web_devices::Devices::new(&tmp.path().join("state")).access().unwrap().devices.len(), 1, "also if it does not say what it is");
    assert_eq!(otk_ws()["type"], "denied", "a code works only once");
    let mut plain = connect_ws(srv.addr, token);
    assert!(next_json(&mut plain).get("token").is_none(), "a page that already has the token is not sent it");
    srv.stop();
}

#[test]
fn a_browser_that_only_listens_is_asked_while_there_is_news_and_stays() {
    let tmp = TempDir::new("capy-web-quiet");
    let (dist, seen) = (tmp.path().join("dist"), tmp.path().join("seen"));
    fs::create_dir_all(&dist).unwrap();
    fs::create_dir_all(&seen).unwrap();
    let state = WebState::new(tmp.path().join("unused.sock"), tmp.path().join("config"), tmp.path().join("state"));
    let patience = Patience { ask_after: Duration::from_millis(300), answer_within: Duration::from_millis(600) };
    let srv = server::start("127.0.0.1:0", ServerConfig { token: "quiet-secret-token-0000".into(), dist_dir: dist, state, patience }).unwrap();
    let mut ws = connect_ws(srv.addr, "quiet-secret-token-0000");
    next_json(&mut ws);
    ws.send(Message::Text(json!({ "type": "invoke", "id": 1, "cmd": "fs_watch", "args": { "dirs": [seen.to_str().unwrap()] } }).to_string())).unwrap();
    let is_done = std::sync::atomic::AtomicBool::new(false);
    let (mut news, mut asked) = (0, 0);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for n in 0.. {
                if is_done.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                fs::write(seen.join(format!("{n}.txt")), "").unwrap();
                // One at a time: several together wake the connection once more, with nothing to send.
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let end = Instant::now() + Duration::from_secs(2);
        let ended = loop {
            match ws.read() {
                Ok(Message::Ping(_)) => asked += 1,
                Ok(_) => news += 1,
                Err(e) => break Some(e),
            }
            if Instant::now() > end {
                break None;
            }
        };
        is_done.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(ended.is_none(), "put out after {news} news and {asked} questions: {ended:?}");
    });
    assert!(news > 5 && asked > 1, "{news} news, {asked} questions; with 1, the user has no inotify instance left (fs.inotify.max_user_instances)");
    srv.stop();
}

#[test]
fn a_file_larger_than_what_the_socket_takes_at_once_arrives_whole() {
    let tmp = TempDir::new("capy-web-large");
    let token = "large-secret-token-0000";
    let srv = start_server(tmp.path(), tmp.path().join("unused.sock"), token);
    let path = tmp.path().join("large.bin");
    let large: Vec<u8> = (0..12_000_000u32).map(|n| (n % 251) as u8).collect();
    fs::write(&path, &large).unwrap();
    let mut ws = connect_ws(srv.addr, token);
    next_json(&mut ws);
    for id in [1, 2] {
        ws.send(Message::Text(json!({ "type": "invoke", "id": id, "cmd": "file_bytes", "args": { "path": path } }).to_string())).unwrap();
    }
    // Both wait for a browser that is slow to read.
    std::thread::sleep(Duration::from_millis(300));
    let mut ids: Vec<u8> = (0..2).map(|_| {
        let Message::Binary(reply) = ws.read().unwrap() else { panic!("not the file") };
        assert!(reply[4..] == large[..]);
        reply[0]
    }).collect();
    ids.sort();
    assert_eq!(ids, [1, 2]);
    srv.stop();
}

#[test]
fn each_browser_keeps_its_own_watch_set() {
    let tmp = TempDir::new("capy-web-watch");
    let token = "watch-secret-token-0000";
    let srv = start_server(tmp.path(), tmp.path().join("unused.sock"), token);
    let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
    fs::create_dir_all(&a).unwrap();
    fs::create_dir_all(&b).unwrap();
    let mut one = connect_ws(srv.addr, token);
    let mut two = connect_ws(srv.addr, token);
    let _ = (next_json(&mut one), next_json(&mut two));
    let watch = |ws: &mut tungstenite::WebSocket<_>, dir: &Path| {
        ws.send(Message::Text(json!({ "type": "invoke", "id": 1, "cmd": "fs_watch", "args": { "dirs": [dir.to_str().unwrap()] } }).to_string())).unwrap();
        assert_eq!(next_json(ws)["type"], "ok");
    };
    watch(&mut one, &a);
    watch(&mut two, &b);
    // The second browser's watch must not replace the first one's.
    fs::write(a.join("x.txt"), "1").unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut seen = false;
    if let tungstenite::stream::MaybeTlsStream::Plain(stream) = one.get_mut() {
        stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    }
    while Instant::now() < deadline && !seen {
        let msg = next_json(&mut one);
        seen = msg["type"] == "event" && msg["event"] == "fs-changed" && msg["payload"] == a.to_str().unwrap();
    }
    assert!(seen, "the first browser stopped getting changes of its own folder");
    srv.stop();
}

#[test]
fn a_pinned_origin_serves_only_that_medium_and_drops_the_others() {
    let tmp = TempDir::new("capy-web-origin");
    let token = "origin-secret-token-0000";
    let dist = tmp.path().join("dist");
    fs::create_dir_all(&dist).unwrap();
    fs::write(dist.join("index.html"), "<title>capy</title>").unwrap();
    let state = WebState::new(tmp.path().join("unused.sock"), tmp.path().join("config"), tmp.path().join("state"));
    let srv = server::start("127.0.0.1:0", ServerConfig { token: token.into(), dist_dir: dist, state: state.clone(), patience: Default::default() }).unwrap();
    let host = srv.addr.to_string();
    assert!(state.pin_origin(&format!("http://{host}")));

    // The loopback medium: page and WebSocket work.
    assert!(http_raw(srv.addr, &format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n")).starts_with("HTTP/1.1 200"));
    let mut local = connect_ws(srv.addr, token);
    assert_eq!(next_json(&mut local)["type"], "hello");

    // A tunnel comes up: the loopback page and its open connection are gone, only the tunnel's
    // origin is served (as cloudflared forwards it: Host and Origin of the public hostname).
    state.add_otk("0123456789abcdef0123456789abcdef");
    assert!(state.pin_origin("https://abc.trycloudflare.com/#token=x"));
    assert!(!state.take_otk("0123456789abcdef0123456789abcdef", state.sessions().run().0), "a code of the address of before");
    if let tungstenite::stream::MaybeTlsStream::Plain(tcp) = local.get_mut() {
        tcp.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    }
    let dropped = (0..50).any(|_| match local.read() {
        Ok(Message::Close(_)) | Err(_) => true,
        Ok(_) => false,
    });
    assert!(dropped, "the connection from the medium left behind closes");
    let misdirected = http_raw(srv.addr, &format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n"));
    assert!(misdirected.starts_with("HTTP/1.1 421"));
    assert!(misdirected.contains("X-Capy-Web: 1"), "the tunnel check must see capy-web answered: {misdirected}");
    let page = http_raw(srv.addr, "GET / HTTP/1.1\r\nHost: abc.trycloudflare.com\r\n\r\n");
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    assert!(http_raw(srv.addr, "GET / HTTP/1.1\r\nHost: other.trycloudflare.com\r\n\r\n").starts_with("HTTP/1.1 421"));
    let upgrade = |origin: &str, host: &str| {
        http_raw(
            srv.addr,
            &format!(
                "GET /ws HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                 Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nOrigin: {origin}\r\n\r\n"
            ),
        )
    };
    assert!(upgrade(&format!("http://{host}"), &host).starts_with("HTTP/1.1 421"));
    assert!(upgrade("http://abc.trycloudflare.com", "abc.trycloudflare.com").starts_with("HTTP/1.1 403"), "scheme counts");
    assert!(upgrade("https://abc.trycloudflare.com", "abc.trycloudflare.com").starts_with("HTTP/1.1 101"));
    srv.stop();
}

const HOME: &str = "https://capy.example.com";

/// A `capy-web` behind the user's own domain, over the same state each time.
fn start_at_home(tmp: &Path, run_token: &str) -> RunningServer {
    let dist = tmp.join("dist");
    fs::create_dir_all(&dist).unwrap();
    fs::write(dist.join("index.html"), "<title>capy</title>").unwrap();
    let state = WebState::new(tmp.join("unused.sock"), tmp.join("config"), tmp.join("state"));
    assert!(state.pin_origin(HOME));
    server::start("127.0.0.1:0", ServerConfig { token: run_token.into(), dist_dir: dist, state, patience: Default::default() }).unwrap()
}

type Ws = tungstenite::WebSocket<TcpStream>;

/// Enters with what the page would send, and gives the first answer.
fn enter(srv: &RunningServer, auth: Value) -> (Ws, Value) {
    let stream = TcpStream::connect(srv.addr).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let req = Request::builder()
        .uri("ws://capy.example.com/ws")
        .header("Host", "capy.example.com")
        .header("Origin", HOME)
        .header("Connection", "Upgrade")
        .header("Upgrade", "websocket")
        .header("Sec-WebSocket-Version", "13")
        .header("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ==")
        .body(())
        .unwrap();
    let (mut ws, _) = tungstenite::client(req, stream).unwrap();
    let mut first = auth;
    first["type"] = json!("auth");
    ws.send(Message::Text(first.to_string())).unwrap();
    let answer = read_json(&mut ws).unwrap();
    (ws, answer)
}

fn read_json(ws: &mut Ws) -> Option<Value> {
    loop {
        match ws.read() {
            Ok(Message::Text(text)) => return serde_json::from_str(&text).ok(),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

fn call(ws: &mut Ws, cmd: &str, args: Value) -> Value {
    ws.send(Message::Text(json!({ "type": "invoke", "id": 7, "cmd": cmd, "args": args }).to_string())).unwrap();
    loop {
        let answer = read_json(ws).expect("it is still connected");
        assert_ne!(answer["type"], "denied", "{answer}");
        if answer["id"] == 7 {
            return answer;
        }
    }
}

/// What a page is told when it is put out, past any event.
fn put_out(ws: &mut Ws) -> Value {
    loop {
        let said = read_json(ws).expect("it says why before closing");
        if said["type"] == "denied" {
            return said["reason"].clone();
        }
    }
}

fn http_status(srv: &RunningServer, path: &str) -> String {
    let mut stream = TcpStream::connect(srv.addr).unwrap();
    write!(stream, "GET {path} HTTP/1.1\r\nHost: capy.example.com\r\nConnection: close\r\n\r\n").unwrap();
    let mut text = Vec::new();
    stream.read_to_end(&mut text).unwrap();
    String::from_utf8_lossy(&text).lines().next().unwrap_or_default().to_owned()
}

const RUN: &str = "first-run-token-00000000";

#[test]
fn a_linked_browser_enters_after_a_restart_without_the_new_token() {
    let tmp = TempDir::new("capy-web-linked");
    let srv = start_at_home(tmp.path(), RUN);
    let (_ws, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "Chrome · Android" } }));
    let token = hello["device"]["token"].as_str().unwrap().to_owned();
    assert!(hello.get("token").is_none());
    srv.stop();

    let srv = start_at_home(tmp.path(), "second-run-token-0000000");
    assert_eq!(enter(&srv, json!({ "token": RUN })).1, json!({ "type": "denied", "reason": "token" }));
    let (mut ws, hello) = enter(&srv, json!({ "deviceToken": token, "device": { "name": "x" } }));
    assert_eq!(hello["type"], "hello");
    assert!(hello["device"]["id"].is_string() && hello["device"].get("token").is_none(), "it is not linked twice");
    let listed = call(&mut ws, "web_devices_list", json!({}));
    let devices = listed["value"].as_array().or(listed["result"].as_array()).unwrap_or_else(|| panic!("{listed}"));
    assert_eq!(devices.len(), 1);
    assert_eq!((devices[0]["name"].as_str(), devices[0]["isThis"].as_bool()), (Some("Chrome · Android"), Some(true)));
    assert!(devices[0].get("hash").is_none());
    srv.stop();
}

#[test]
fn revoking_puts_out_that_browser_alone_from_any_process() {
    let tmp = TempDir::new("capy-web-revoke");
    let srv = start_at_home(tmp.path(), RUN);
    let (mut lost, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "lost" } }));
    let (mut kept, kept_hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "kept" } }));
    let key = |hello: &Value| hello["pluginBase"].as_str().unwrap().rsplit('/').next().unwrap().to_owned();
    assert_ne!(key(&hello), key(&kept_hello));
    let (_again, same) = enter(&srv, json!({ "deviceToken": kept_hello["device"]["token"] }));
    assert_eq!(key(&same), key(&kept_hello), "a page that comes back does not have to load again");

    let start = std::time::Instant::now();
    capy_core::web_devices::Devices::new(&tmp.path().join("state")).revoke(hello["device"]["id"].as_str().unwrap()).unwrap();
    assert_eq!(put_out(&mut lost), "revoked");
    assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
    assert_eq!(enter(&srv, json!({ "deviceToken": hello["device"]["token"] })).1["reason"], "revoked");
    assert!(!srv_has_key(&srv, &key(&hello)) && srv_has_key(&srv, &key(&kept_hello)));
    assert!(call(&mut kept, "web_devices_list", json!({})).get("error").is_none());
    srv.stop();
}

#[test]
fn the_backups_of_a_connection_that_was_cut_never_go_over_newer_ones() {
    let tmp = TempDir::new("capy-web-backups");
    let srv = start_at_home(tmp.path(), RUN);
    let (mut cut, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "x" } }));
    let old = "o".repeat(6 * 1024 * 1024);
    for id in 20..28 {
        cut.send(Message::Text(json!({ "type": "invoke", "id": id, "cmd": "backup_write", "args": { "key": "p1", "json": old, "turn": { "page": "a", "number": id } } }).to_string())).unwrap();
    }
    let (mut ws, _) = enter(&srv, json!({ "deviceToken": hello["device"]["token"] }));
    assert!(call(&mut ws, "backup_write", json!({ "key": "p1", "json": "new", "turn": { "page": "a", "number": 30 } })).get("error").is_none());
    drop(cut);
    std::thread::sleep(Duration::from_millis(800));
    let read = call(&mut ws, "backup_read", json!({ "key": "p1" })).to_string();
    assert!(read.len() < 200 && read.contains("new"), "{} bytes", read.len());
    srv.stop();
}

#[test]
fn a_linked_browser_asks_for_notices_and_loses_them_when_revoked() {
    let tmp = TempDir::new("capy-web-notices");
    let srv = start_at_home(tmp.path(), RUN);
    let (mut ws, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "phone" } }));
    let id = hello["device"]["id"].as_str().unwrap();
    assert!(call(&mut ws, "web_push_key", json!({})).to_string().len() > 87);
    let to = |endpoint: &str| json!({ "subscription": { "endpoint": endpoint, "p256dh": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4", "auth": "BTBZMqHH6r4Tts7J_aSIgg", "agents": false } });
    assert!(call(&mut ws, "web_push_subscribe", to("https://127.0.0.1/inside")).get("error").is_some());
    assert!(call(&mut ws, "web_push_subscribe", to("https://fcm.googleapis.com/fcm/send/a")).get("error").is_none());
    assert!(call(&mut ws, "web_devices_list", json!({})).to_string().contains("\"notices\":true"));

    let state = tmp.path().join("state");
    let notices = capy_core::notices::Notices::new(&state);
    notices.add(serde_json::from_value(json!({ "kind": "message", "title": "claude", "text": "Listo", "tab": "t1" })).unwrap()).unwrap();
    let listed = call(&mut ws, "notices_list", json!({})).to_string();
    assert!(listed.contains("Listo") && listed.contains("notices.json"), "{listed}");
    assert!(call(&mut ws, "notice_add", json!({ "notice": {} })).get("error").is_some(), "only the window tells");

    let devices = capy_core::web_devices::Devices::new(&state);
    assert!(devices.subscription(id).unwrap().is_some());
    devices.revoke(id).unwrap();
    assert!(devices.subscription(id).unwrap().is_none());
    srv.stop();
}

/// Uploads say 403 to a key that is not of this run, before they read anything.
fn srv_has_key(srv: &RunningServer, key: &str) -> bool {
    let mut stream = TcpStream::connect(srv.addr).unwrap();
    write!(stream, "POST /capy-upload/{key}?name=a.txt HTTP/1.1\r\nHost: capy.example.com\r\nOrigin: {HOME}\r\nContent-Length: 1\r\nConnection: close\r\n\r\nx").unwrap();
    let mut text = Vec::new();
    let _ = stream.read_to_end(&mut text);
    String::from_utf8_lossy(&text).starts_with("HTTP/1.1 200")
}

#[test]
fn what_a_browser_left_in_the_queue_is_not_run_after_it_is_revoked() {
    let tmp = TempDir::new("capy-web-queue");
    let srv = start_at_home(tmp.path(), RUN);
    let (mut ws, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "x" } }));
    // It is the browser that asks for it, so what follows is already sent when it is revoked.
    ws.send(Message::Text(json!({ "type": "invoke", "id": 1, "cmd": "web_device_revoke", "args": { "id": hello["device"]["id"] } }).to_string())).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    for id in 2..40 {
        let args = json!({ "parent": tmp.path(), "relative": format!("late-{id}"), "dir": true, "host": null });
        let _ = ws.send(Message::Text(json!({ "type": "invoke", "id": id, "cmd": "fs_create", "args": args }).to_string()));
    }
    assert_eq!(put_out(&mut ws), "revoked");
    assert!(read_json(&mut ws).is_none(), "and it is closed");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!fs::read_dir(tmp.path()).unwrap().flatten().any(|entry| entry.file_name().to_string_lossy().starts_with("late")));
    srv.stop();
}

/// With the folder in another place, what watches it tells nothing.
#[test]
fn a_change_that_was_not_noticed_counts_at_the_next_thing_it_does() {
    let tmp = TempDir::new("capy-web-moved");
    let srv = start_at_home(tmp.path(), RUN);
    let (mut ws, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "x" } }));
    let folder = tmp.path().join("state/web-devices");
    let aside = tmp.path().join("aside");
    fs::create_dir(&aside).unwrap();
    for entry in fs::read_dir(&folder).unwrap().flatten() {
        fs::copy(entry.path(), aside.join(entry.file_name())).unwrap();
    }
    // At once, so the list is never missing.
    let (from, to) = (std::ffi::CString::new(aside.to_str().unwrap()).unwrap(), std::ffi::CString::new(folder.to_str().unwrap()).unwrap());
    // SAFETY: two valid paths.
    assert_eq!(unsafe { libc::renameat2(libc::AT_FDCWD, from.as_ptr(), libc::AT_FDCWD, to.as_ptr(), libc::RENAME_EXCHANGE) }, 0);
    assert!(call(&mut ws, "web_devices_list", json!({})).get("error").is_none(), "nothing changed for it");
    capy_core::web_devices::Devices::new(&tmp.path().join("state")).revoke(hello["device"]["id"].as_str().unwrap()).unwrap();
    let _ = ws.send(Message::Text(json!({ "type": "invoke", "id": 9, "cmd": "fs_create", "args": { "parent": tmp.path(), "relative": "late", "dir": true, "host": null } }).to_string()));
    assert_eq!(put_out(&mut ws), "revoked");
    assert!(!tmp.path().join("late").exists());
    srv.stop();
}

#[test]
fn a_revoked_browser_that_brings_a_wrong_token_is_told_about_that_one() {
    let tmp = TempDir::new("capy-web-wrong");
    let srv = start_at_home(tmp.path(), RUN);
    let old = "0".repeat(64);
    assert_eq!(enter(&srv, json!({ "deviceToken": old })).1["reason"], "revoked");
    assert_eq!(enter(&srv, json!({ "deviceToken": old, "token": "not-the-token" })).1["reason"], "token");
    assert!(enter(&srv, json!({ "deviceToken": old, "token": RUN, "device": { "name": "x" } })).1["device"]["token"].is_string());
    srv.stop();
}

#[test]
fn a_revoked_browser_comes_back_only_with_a_new_code() {
    let tmp = TempDir::new("capy-web-stays-out");
    let dist = tmp.path().join("dist");
    fs::create_dir_all(&dist).unwrap();
    let state = WebState::new(tmp.path().join("unused.sock"), tmp.path().join("config"), tmp.path().join("state"));
    assert!(state.pin_origin(HOME));
    let srv = server::start("127.0.0.1:0", ServerConfig { token: RUN.into(), dist_dir: dist, state: state.clone(), patience: Default::default() }).unwrap();
    let (_ws, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "lost" } }));
    let own = hello["device"]["token"].as_str().unwrap();
    capy_core::web_devices::Devices::new(&tmp.path().join("state")).revoke(hello["device"]["id"].as_str().unwrap()).unwrap();
    for sent in [json!({ "deviceToken": own, "token": RUN, "device": { "name": "lost" } }), json!({ "deviceToken": own, "token": RUN })] {
        assert_eq!(enter(&srv, sent).1, json!({ "type": "denied", "reason": "revoked" }));
    }
    assert_eq!(enter(&srv, json!({ "deviceToken": own, "token": "not-the-token" })).1["reason"], "token");
    assert!(enter(&srv, json!({ "token": RUN, "device": { "name": "another" } })).1["device"]["token"].is_string(), "the token still opens for the others");

    let code = "c".repeat(32);
    assert!(state.add_otk(&code));
    let back = enter(&srv, json!({ "deviceToken": own, "otk": code, "device": { "name": "found" } })).1;
    assert!(back["device"]["token"].as_str().is_some_and(|token| token != own), "{back}");
    assert_eq!(enter(&srv, json!({ "deviceToken": back["device"]["token"] })).1["type"], "hello");
    srv.stop();
}

#[test]
fn revoking_all_puts_out_every_browser_and_changes_the_token() {
    let tmp = TempDir::new("capy-web-all");
    let dist = tmp.path().join("dist");
    fs::create_dir_all(&dist).unwrap();
    let state = WebState::new(tmp.path().join("unused.sock"), tmp.path().join("config"), tmp.path().join("state"));
    assert!(state.pin_origin(HOME));
    let srv = server::start("127.0.0.1:0", ServerConfig { token: RUN.into(), dist_dir: dist, state: state.clone(), patience: Default::default() }).unwrap();
    let (told, renewed) = std::sync::mpsc::channel();
    state.sessions().on_renewed(move |token| told.send(token.to_owned()).unwrap());
    assert_eq!(renewed.recv().unwrap(), RUN);
    let (mut linked, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "linked" } }));
    let (mut unlinked, unlinked_hello) = enter(&srv, json!({ "token": RUN }));
    let key = |hello: &Value| hello["pluginBase"].as_str().unwrap().rsplit('/').next().unwrap().to_owned();
    let code = "d".repeat(32);
    assert!(state.add_otk(&code));

    let start = std::time::Instant::now();
    capy_core::web_devices::Devices::new(&tmp.path().join("state")).revoke_all().unwrap();
    assert_eq!((put_out(&mut linked), put_out(&mut unlinked)), ("revoked".into(), "revoked".into()));
    let new = renewed.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
    assert!(!srv_has_key(&srv, &key(&hello)) && !srv_has_key(&srv, &key(&unlinked_hello)));
    let own = &hello["device"]["token"];
    for (sent, reason) in [(json!({ "token": RUN }), "token"), (json!({ "otk": code }), "token"), (json!({ "deviceToken": own }), "revoked"), (json!({ "deviceToken": own, "token": new }), "revoked")] {
        assert_eq!(enter(&srv, sent.clone()).1["reason"], reason, "{sent}");
    }
    let (mut again, _) = enter(&srv, json!({ "token": new, "device": { "name": "again" } }));
    assert!(call(&mut again, "web_devices_list", json!({})).get("error").is_none());
    srv.stop();

    // A fixed token is the same in the next start.
    let srv = start_at_home(tmp.path(), RUN);
    assert_eq!(enter(&srv, json!({ "token": RUN })).1["reason"], "token");
    srv.stop();
}

#[test]
fn a_list_that_could_not_be_read_at_the_start_lets_no_fixed_token_in() {
    let tmp = TempDir::new("capy-web-start-broken");
    let devices = capy_core::web_devices::Devices::new(&tmp.path().join("state"));
    devices.block(RUN).unwrap();
    let file = tmp.path().join("state/web-devices/devices.json");
    let good = fs::read_to_string(&file).unwrap();
    fs::write(&file, "{ broken").unwrap();
    let state = WebState::new(tmp.path().join("unused.sock"), tmp.path().join("config"), tmp.path().join("state"));
    state.sessions().begin(RUN);
    let first = state.sessions().run_token().unwrap();
    assert_ne!(first, RUN);
    fs::write(&file, good).unwrap();
    assert_eq!(state.sessions().run_token().unwrap(), first, "nobody revoked all");
    devices.revoke_all().unwrap();
    assert_ne!(state.sessions().run_token().unwrap(), first);
}

#[test]
fn a_shorter_term_puts_out_who_is_past_it() {
    let tmp = TempDir::new("capy-web-term");
    let srv = start_at_home(tmp.path(), RUN);
    let (mut ws, _) = enter(&srv, json!({ "token": RUN, "device": { "name": "x" } }));
    let file = tmp.path().join("state/web-devices/devices.json");
    let mut stored: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    stored["devices"][0]["created"] = json!(stored["devices"][0]["created"].as_u64().unwrap() - 10 * 24 * 60 * 60);
    let whole = tmp.path().join("whole.json");
    fs::write(&whole, stored.to_string()).unwrap();
    fs::rename(&whole, &file).unwrap();
    assert!(call(&mut ws, "web_devices_set_days", json!({ "days": 11 })).get("error").is_none());
    assert!(call(&mut ws, "web_devices_days", json!({})).to_string().contains("11"));
    capy_core::web_devices::Devices::new(&tmp.path().join("state")).set_days(7).unwrap();
    assert_eq!(put_out(&mut ws), "expired");
    srv.stop();
}

#[test]
fn a_browser_goes_out_when_its_token_ends_and_can_be_linked_again_with_the_address() {
    let tmp = TempDir::new("capy-web-ends");
    let srv = start_at_home(tmp.path(), RUN);
    let (mut ws, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "x" } }));
    let file = tmp.path().join("state/web-devices/devices.json");
    let mut stored: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let ends = 90 * 24 * 60 * 60 - 2;
    stored["devices"][0]["created"] = json!(stored["devices"][0]["created"].as_u64().unwrap() - ends);
    // At once, as capy does: half a list is a broken one, and puts it out for that.
    let whole = tmp.path().join("whole.json");
    fs::write(&whole, stored.to_string()).unwrap();
    fs::rename(&whole, &file).unwrap();
    // Nothing else changes the list: the time alone puts it out, when it does something.
    std::thread::sleep(Duration::from_millis(2500));
    ws.send(Message::Text(json!({ "type": "invoke", "id": 1, "cmd": "web_devices_list", "args": {} }).to_string())).unwrap();
    assert_eq!(put_out(&mut ws), "expired");
    let own = &hello["device"]["token"];
    assert_eq!(enter(&srv, json!({ "deviceToken": own })).1["reason"], "expired");
    assert!(enter(&srv, json!({ "deviceToken": own, "token": RUN, "device": { "name": "x" } })).1["device"]["token"].is_string());
    srv.stop();
}

/// The same, for what does not pass through the socket.
#[test]
fn a_key_ends_with_its_device_also_when_nothing_was_noticed() {
    let tmp = TempDir::new("capy-web-key");
    let state = WebState::new(tmp.path().join("unused.sock"), tmp.path().join("config"), tmp.path().join("state"));
    state.sessions().begin(RUN);
    let sent = serde_json::from_value(json!({ "type": "auth", "token": RUN, "device": { "name": "x" } })).unwrap();
    let device = capy_web::sessions::sign_in(&state, "https://capy.example.com", sent).ok().unwrap().device.unwrap();
    let key = state.sessions().key(Some(&device));
    assert!(state.sessions().is_key(&key));
    let folder = tmp.path().join("state/web-devices");
    fs::rename(&folder, tmp.path().join("aside")).unwrap();
    fs::create_dir(&folder).unwrap();
    assert!(!state.sessions().is_key(&key));
}

#[test]
fn a_quick_tunnel_links_nobody_however_it_is_written() {
    let tmp = TempDir::new("capy-web-quick");
    let state = WebState::new(tmp.path().join("unused.sock"), tmp.path().join("config"), tmp.path().join("state"));
    state.sessions().begin(RUN);
    for origin in ["https://abc-def.trycloudflare.com", "https://ABC-def.trycloudflare.com/", "https://abc-def.trycloudflare.com:443", "https://abc-def.trycloudflare.com."] {
        let sent = serde_json::from_value(json!({ "type": "auth", "token": RUN, "device": { "name": "x" } })).unwrap();
        let signed = capy_web::sessions::sign_in(&state, origin, sent).ok().unwrap();
        assert!(signed.device.is_none(), "{origin}");
    }
}

/// Two answers that fill the socket and stay under the limit that would close it anyway.
#[test]
fn a_browser_that_does_not_read_is_put_out_too() {
    let tmp = TempDir::new("capy-web-deaf");
    let srv = start_at_home(tmp.path(), RUN);
    let (mut deaf, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "deaf" } }));
    let big = tmp.path().join("big.txt");
    fs::write(&big, "x".repeat(4 * 1024 * 1024)).unwrap();
    for id in 0..2 {
        deaf.send(Message::Text(json!({ "type": "invoke", "id": id, "cmd": "file_read", "args": { "path": big, "host": null } }).to_string())).unwrap();
    }
    std::thread::sleep(Duration::from_millis(500));
    let mut create = |name: &str| {
        let args = json!({ "parent": tmp.path(), "relative": name, "dir": true, "host": null });
        let _ = deaf.send(Message::Text(json!({ "type": "invoke", "id": 99, "cmd": "fs_create", "args": args }).to_string()));
        std::thread::sleep(Duration::from_millis(500));
        tmp.path().join(name).exists()
    };
    assert!(create("early"), "it is still connected");
    capy_core::web_devices::Devices::new(&tmp.path().join("state")).revoke(hello["device"]["id"].as_str().unwrap()).unwrap();
    assert!(!create("late"), "what it sends after is not run");
    srv.stop();
}

/// What is always asked for again, so that a new version is seen.
#[test]
fn the_files_of_the_installed_app_are_never_kept() {
    let tmp = TempDir::new("capy-web-pwa");
    let srv = start_at_home(tmp.path(), RUN);
    let dist = fs::read_dir(tmp.path()).unwrap().flatten().map(|entry| entry.path()).find(|path| path.join("index.html").is_file()).unwrap();
    for name in ["sw.js", "offline.html", "manifest.webmanifest", "other.js"] {
        fs::write(dist.join(name), "x").unwrap();
    }
    let head = |path: &str| {
        let mut stream = TcpStream::connect(srv.addr).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: capy.example.com\r\nConnection: close\r\n\r\n").unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        text
    };
    for path in ["/", "/sw.js", "/offline.html", "/manifest.webmanifest"] {
        assert!(head(path).contains("Cache-Control: no-cache"), "{path}");
    }
    assert!(head("/manifest.webmanifest").contains("Content-Type: application/manifest+json"));
    assert!(head("/other.js").contains("max-age=3600"));
    srv.stop();
}

#[test]
fn a_broken_list_lets_in_only_the_token_of_the_run() {
    let tmp = TempDir::new("capy-web-broken");
    let srv = start_at_home(tmp.path(), RUN);
    let (mut ws, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "x" } }));
    fs::write(tmp.path().join("state/web-devices/devices.json"), "{ broken").unwrap();
    assert_eq!(put_out(&mut ws), "unreadable", "it is not told that it was revoked");
    assert_eq!(enter(&srv, json!({ "deviceToken": hello["device"]["token"] })).1["reason"], "unreadable");
    assert_eq!(enter(&srv, json!({ "deviceToken": hello["device"]["token"], "token": RUN })).1["reason"], "unreadable", "it may be a revoked one");
    let (mut ws, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "x" } }));
    assert!(hello["deviceError"].as_str().unwrap().contains("devices.json"));
    assert!(call(&mut ws, "web_devices_list", json!({}))["error"].as_str().unwrap().contains("devices.json"));
    srv.stop();
}

#[test]
fn a_revoked_browser_that_brings_an_old_code_is_told_about_the_code() {
    let tmp = TempDir::new("capy-web-old-code");
    let srv = start_at_home(tmp.path(), RUN);
    let sent = json!({ "deviceToken": "r".repeat(64), "otk": "u".repeat(32), "device": { "name": "x" } });
    assert_eq!(enter(&srv, sent).1["reason"], "token");
    assert_eq!(enter(&srv, json!({ "deviceToken": "r".repeat(64) })).1["reason"], "revoked");
    srv.stop();
}

#[test]
fn a_page_of_before_enters_without_being_linked() {
    let tmp = TempDir::new("capy-web-before");
    let srv = start_at_home(tmp.path(), RUN);
    let (_ws, hello) = enter(&srv, json!({ "token": RUN }));
    assert!(hello["type"] == "hello" && hello.get("device").is_none());
    assert!(http_status(&srv, "/").contains("200"));
    assert!(capy_core::web_devices::Devices::new(&tmp.path().join("state")).access().unwrap().devices.is_empty());
    srv.stop();
}

#[test]
fn a_browser_tells_its_screen_and_leaves_when_it_disconnects() {
    let tmp = TempDir::new("capy-web-screens");
    let dist = tmp.path().join("dist");
    fs::create_dir_all(&dist).unwrap();
    fs::write(dist.join("index.html"), "<title>capy</title>").unwrap();
    let state = WebState::new(tmp.path().join("unused.sock"), tmp.path().join("config"), tmp.path().join("state"));
    let screens_dir = state.screens_dir().to_path_buf();
    assert!(state.pin_origin(HOME));
    let srv = server::start("127.0.0.1:0", ServerConfig { token: RUN.into(), dist_dir: dist, state, patience: Default::default() }).unwrap();

    let (mut ws, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "Chrome · Android" } }));
    assert_eq!(hello["type"], "hello");
    let reply = call(&mut ws, "screen_tell", json!({ "screen": { "width": 390, "height": 800, "scale": 3, "touch": true, "visible": true } }));
    assert!(reply.get("error").is_none(), "{reply}");

    let deadline = Instant::now() + Duration::from_secs(3);
    let found = loop {
        let found = capy_core::screens::all(&screens_dir);
        if !found.is_empty() || Instant::now() >= deadline {
            break found;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].device, "Chrome · Android");
    assert_eq!((found[0].width, found[0].height, found[0].scale, found[0].touch, found[0].visible), (390, 800, 3.0, true, true));

    let _ = ws.close(None);
    drop(ws);
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let found = capy_core::screens::all(&screens_dir);
        if found.is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "the screen stayed after the browser left: {found:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
    srv.stop();
}

#[test]
fn a_browser_lists_panels_and_cannot_sign_in_or_allow_agents() {
    let tmp = TempDir::new("capy-web-browser-list");
    let srv = start_at_home(tmp.path(), RUN);
    let (mut ws, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "Chrome · Android" } }));
    assert_eq!(hello["type"], "hello");
    let listed = call(&mut ws, "browser_list", json!({}));
    assert!(listed["value"].is_array(), "{listed}");
    for (cmd, args) in [
        ("browser_sign_in", json!({ "browser": "chrome", "profile": "default", "url": "https://a.b/" })),
        ("browser_agent_allow", json!({ "profile": "agent.1", "allowed": true })),
    ] {
        let reply = call(&mut ws, cmd, args);
        let error = reply["error"].as_str().unwrap_or_else(|| panic!("{cmd}: {reply}"));
        assert!(error.contains("desconocido"), "{cmd}: {reply}");
    }
    srv.stop();
}

#[test]
fn a_browser_refuses_addresses_panels_and_files_it_cannot_use() {
    let tmp = TempDir::new("capy-web-browser-refuse");
    let srv = start_at_home(tmp.path(), RUN);
    let (mut ws, hello) = enter(&srv, json!({ "token": RUN, "device": { "name": "Chrome · Android" } }));
    assert_eq!(hello["type"], "hello");
    ws.send(Message::Text(
        json!({
            "type": "invoke",
            "id": 7,
            "cmd": "browser_open",
            "args": {
                "panel": "p1",
                "browser": "chrome",
                "profile": "default",
                "url": "file:///etc/passwd",
                "viewer": "v1",
                "size": { "width": 800, "height": 600, "scale": 1 }
            },
            "channels": { "events": 100 }
        })
        .to_string(),
    ))
    .unwrap();
    let opened = loop {
        let answer = read_json(&mut ws).expect("still connected");
        if answer["id"] == 7 {
            break answer;
        }
    };
    let error = opened["error"].as_str().unwrap_or_else(|| panic!("{opened}"));
    assert!(error.contains("https"), "{opened}");

    let navigated = call(&mut ws, "browser_navigate", json!({ "panel": "missing", "url": "https://a.b/" }));
    let error = navigated["error"].as_str().unwrap_or_else(|| panic!("{navigated}"));
    assert!(error.contains("no está abierto"), "{navigated}");

    let files = call(&mut ws, "browser_files", json!({ "panel": "p1", "request": 1, "paths": ["/etc/passwd"] }));
    assert!(files.get("error").is_none(), "{files}");
    assert!(!files.to_string().contains("/etc/passwd"), "{files}");
    assert!(!files.to_string().contains("no está abierto"), "{files}");
    srv.stop();
}

#[test]
fn a_browser_chooses_and_reads_the_orchestrator_of_a_space() {
    let tmp = TempDir::new("capy-web-chat-lead");
    std::env::set_var("XDG_STATE_HOME", tmp.path().join("state-home"));
    let daemon = TestDaemon::start(tmp.path());
    let dist = tmp.path().join("dist");
    fs::create_dir_all(&dist).unwrap();
    fs::write(dist.join("index.html"), "<title>capy</title>").unwrap();
    let state = WebState::new(daemon.socket.clone(), tmp.path().join("config"), tmp.path().join("state"));
    assert!(state.pin_origin(HOME));
    let srv = server::start("127.0.0.1:0", ServerConfig { token: RUN.into(), dist_dir: dist, state, patience: Default::default() }).unwrap();
    let (mut ws, hello) = enter(&srv, json!({ "token": RUN }));
    assert_eq!(hello["type"], "hello");

    ws.send(Message::Text(
        json!({
            "type": "invoke",
            "id": 30,
            "cmd": "term_spawn",
            "args": { "cols": 80, "rows": 24, "argv": ["/bin/sh", "-c", "sleep 10"] },
            "channels": { "events": 100 }
        })
        .to_string(),
    ))
    .unwrap();
    let spawned = loop {
        let answer = read_json(&mut ws).expect("still connected");
        if answer["id"] == 30 && answer["type"] != "chan" {
            break answer;
        }
    };
    assert_eq!(spawned["type"], "ok", "{spawned}");
    let sid = spawned["value"]["id"].as_u64().unwrap();

    let read = call(&mut ws, "chat_read", json!({}));
    assert_eq!(read["type"], "ok", "{read}");
    let open = read["value"]["open"].as_array().unwrap();
    let pair = open.iter().find(|pair| pair[0].as_u64() == Some(sid)).unwrap_or_else(|| panic!("terminal {sid} is not open: {read}"));
    let started = pair[1].as_u64().unwrap();

    let lead = call(&mut ws, "chat_lead", json!({ "space": "s1", "who": [sid, started] }));
    assert_eq!(lead["type"], "ok", "{lead}");
    let read = call(&mut ws, "chat_read", json!({}));
    assert_eq!(read["value"]["orchestrators"]["s1"], json!(format!("{sid}:{started}")), "{read}");
    let wrong = call(&mut ws, "chat_lead", json!({ "space": "s1", "who": [sid, started + 1] }));
    assert_ne!(wrong["type"], "ok", "{wrong}");
    assert!(wrong["error"].as_str().unwrap().contains("no está abierto"), "{wrong}");
    let remove = call(&mut ws, "chat_lead", json!({ "space": "s1", "who": null }));
    assert_eq!(remove["type"], "ok", "{remove}");
    let read = call(&mut ws, "chat_read", json!({}));
    assert!(read["value"]["orchestrators"].get("s1").is_none(), "{read}");

    ws.send(Message::Text(json!({ "type": "invoke", "id": 31, "cmd": "term_kill", "args": { "id": sid } }).to_string())).unwrap();
    let _ = ws.close(None);
    srv.stop();
}
