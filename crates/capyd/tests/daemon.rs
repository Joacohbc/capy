use std::io::BufReader;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use capy_proto::{read_msg, write_msg, ClientMsg, DaemonMsg, SessionId, SpawnSpec, PROTOCOL_VERSION};
use capy_term::frame::Frame;

struct Daemon {
    child: Child,
    socket: PathBuf,
    state_dir: PathBuf,
    _dir: TempDir,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn start_daemon(idle_exit_secs: u64) -> Daemon {
    let dir = std::env::temp_dir().join(format!("capyd-test-{}-{}", std::process::id(), rand_suffix()));
    start_daemon_in(dir, idle_exit_secs)
}

fn start_daemon_in(dir: PathBuf, idle_exit_secs: u64) -> Daemon {
    std::fs::create_dir_all(&dir).unwrap();
    let socket = dir.join("capyd.sock");
    let state_dir = dir.join("terminals");
    let child = Command::new(env!("CARGO_BIN_EXE_capyd"))
        .args([
            "--socket",
            socket.to_str().unwrap(),
            "--state-dir",
            state_dir.to_str().unwrap(),
            "--idle-exit-secs",
            &idle_exit_secs.to_string(),
        ])
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_for(|| socket.exists(), "socket");
    Daemon { child, socket, state_dir, _dir: TempDir(dir) }
}

fn rand_suffix() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
}

fn wait_for(mut cond: impl FnMut() -> bool, what: &str) {
    let start = Instant::now();
    while !cond() {
        assert!(start.elapsed() < Duration::from_secs(5), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

struct Client {
    out: UnixStream,
    input: BufReader<UnixStream>,
}

impl Client {
    fn connect(socket: &Path) -> Client {
        let stream = UnixStream::connect(socket).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut client = Client { out: stream.try_clone().unwrap(), input: BufReader::new(stream) };
        client.send(ClientMsg::Hello { version: PROTOCOL_VERSION, client: "test".into() });
        assert!(matches!(client.recv(), DaemonMsg::Welcome { .. }));
        client
    }

    fn send(&mut self, msg: ClientMsg) {
        write_msg(&mut self.out, &msg).unwrap();
    }

    fn recv(&mut self) -> DaemonMsg {
        read_msg(&mut self.input).unwrap()
    }

    fn recv_until<T>(&mut self, mut pick: impl FnMut(DaemonMsg) -> Option<T>) -> T {
        loop {
            if let Some(v) = pick(self.recv()) {
                return v;
            }
        }
    }

    fn screen_contains(&mut self, id: SessionId, needle: &str) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            self.send(ClientMsg::Frame { req: 99, id, full: true });
            let bytes = self.recv_until(|m| match m {
                DaemonMsg::Frame { req: 99, bytes, .. } => Some(bytes),
                _ => None,
            });
            let frame = Frame::decode(&bytes).unwrap();
            if (0..frame.rows).filter_map(|r| frame.line_text(r)).any(|l| l.contains(needle)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
}

fn spawn_spec(script: &str) -> SpawnSpec {
    SpawnSpec { cwd: None, argv: vec!["sh".into(), "-c".into(), script.into()], env: vec![], cols: 40, rows: 10 }
}

#[test]
fn session_survives_client_disconnect_and_reattaches() {
    let daemon = start_daemon(60);
    let id = {
        let mut a = Client::connect(&daemon.socket);
        a.send(ClientMsg::Spawn { req: 1, spec: spawn_spec("printf 'hello capy'; sleep 30") });
        let id = a.recv_until(|m| match m {
            DaemonMsg::Spawned { req: 1, info } => Some(info.id),
            _ => None,
        });
        a.recv_until(|m| matches!(m, DaemonMsg::Dirty { id: d } if d == id).then_some(()));
        assert!(a.screen_contains(id, "hello capy"));
        id
    };

    let mut b = Client::connect(&daemon.socket);
    b.send(ClientMsg::List { req: 2 });
    let sessions = b.recv_until(|m| match m {
        DaemonMsg::Sessions { req: 2, sessions } => Some(sessions),
        _ => None,
    });
    assert_eq!(sessions.len(), 1);
    assert!(sessions[0].alive);
    b.send(ClientMsg::Attach { req: 3, id });
    b.recv_until(|m| matches!(m, DaemonMsg::Attached { req: 3, .. }).then_some(()));
    assert!(b.screen_contains(id, "hello capy"), "reattached client must see previous output");

    b.send(ClientMsg::Kill { id });
    b.send(ClientMsg::List { req: 4 });
    let sessions = b.recv_until(|m| match m {
        DaemonMsg::Sessions { req: 4, sessions } => Some(sessions),
        _ => None,
    });
    assert!(sessions.is_empty());
}

#[test]
fn input_reaches_the_shell_and_exit_is_reported() {
    let daemon = start_daemon(60);
    let mut c = Client::connect(&daemon.socket);
    c.send(ClientMsg::Spawn { req: 1, spec: spawn_spec("read line; echo got:$line; exit 3") });
    let id = c.recv_until(|m| match m {
        DaemonMsg::Spawned { info, .. } => Some(info.id),
        _ => None,
    });
    c.send(ClientMsg::Input { id, bytes: b"ping\r".to_vec() });
    let code = c.recv_until(|m| match m {
        DaemonMsg::Exited { id: e, code } if e == id => Some(code),
        _ => None,
    });
    assert_eq!(code, Some(3));
    assert!(c.screen_contains(id, "got:ping"));
}

#[test]
fn version_mismatch_is_rejected() {
    let daemon = start_daemon(60);
    let stream = UnixStream::connect(&daemon.socket).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut out = stream.try_clone().unwrap();
    write_msg(&mut out, &ClientMsg::Hello { version: PROTOCOL_VERSION + 1, client: "old".into() }).unwrap();
    let reply: DaemonMsg = read_msg(&mut BufReader::new(stream)).unwrap();
    assert!(matches!(reply, DaemonMsg::Error { req: None, .. }));
}

#[test]
fn second_daemon_on_same_socket_exits_immediately() {
    let daemon = start_daemon(60);
    let status = Command::new(env!("CARGO_BIN_EXE_capyd"))
        .args(["--socket", daemon.socket.to_str().unwrap()])
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    assert!(UnixStream::connect(&daemon.socket).is_ok(), "first daemon must keep serving");
}

#[test]
fn idle_daemon_exits_and_removes_socket() {
    let mut daemon = start_daemon(1);
    wait_for(|| matches!(daemon.child.try_wait(), Ok(Some(_))), "idle exit");
    assert!(!daemon.socket.exists());
}

#[test]
fn cwd_follows_the_shell() {
    let daemon = start_daemon(60);
    let mut c = Client::connect(&daemon.socket);
    c.send(ClientMsg::Spawn { req: 1, spec: spawn_spec("cd /usr && sleep 30") });
    let id = c.recv_until(|m| match m {
        DaemonMsg::Spawned { info, .. } => Some(info.id),
        _ => None,
    });
    let start = Instant::now();
    loop {
        c.send(ClientMsg::Cwd { req: 2, id });
        let path = c.recv_until(|m| match m {
            DaemonMsg::Cwd { req: 2, path } => Some(path),
            _ => None,
        });
        if path.as_deref() == Some(Path::new("/usr")) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "cwd never became /usr: {path:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn agents_are_detected_in_the_foreground_and_forgotten_when_they_leave() {
    let daemon = start_daemon(60);
    let dir = std::env::temp_dir().join(format!("capyd-agent-{}", rand_suffix()));
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("fakeagent");
    std::fs::write(&fake, "#!/bin/sh\nprintf 'thinking'\nsleep 2\nprintf '\\a'\nsleep 30\n").unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();

    let mut c = Client::connect(&daemon.socket);
    c.send(ClientMsg::SetAgents { agents: vec![capy_proto::AgentSpec { name: "fake".into(), matches: vec!["fakeagent".into()], prompts: vec![] }] });
    let spec = SpawnSpec { cwd: None, argv: vec!["sh".into()], env: vec![], cols: 40, rows: 10 };
    c.send(ClientMsg::Spawn { req: 1, spec });
    let id = c.recv_until(|m| match m {
        DaemonMsg::Spawned { info, .. } => Some(info.id),
        _ => None,
    });
    c.send(ClientMsg::Input { id, bytes: format!("{}\r", fake.display()).into_bytes() });
    let mut seen = Vec::new();
    let start = Instant::now();
    while !seen.contains(&capy_proto::AgentState::Waiting) {
        assert!(start.elapsed() < Duration::from_secs(8), "agent states seen: {seen:?}");
        if let DaemonMsg::Agent { id: a, agent, state } = c.recv() {
            assert_eq!(a, id);
            assert_eq!(agent.as_deref(), Some("fake"));
            seen.push(state);
        }
    }
    c.send(ClientMsg::Input { id, bytes: vec![3] });
    let agent = c.recv_until(|m| match m {
        DaemonMsg::Agent { agent, .. } if agent.is_none() => Some(agent),
        _ => None,
    });
    assert_eq!(agent, None);
    c.send(ClientMsg::List { req: 5 });
    let sessions = c.recv_until(|m| match m {
        DaemonMsg::Sessions { req: 5, sessions } => Some(sessions),
        _ => None,
    });
    assert_eq!((sessions[0].agent.clone(), sessions[0].agent_state), (None, capy_proto::AgentState::Idle));
    let _ = std::fs::remove_dir_all(dir);
}

/// A session whose root process is the agent itself (a resumed agent, or a `run` panel that
/// execs it) must be detected too, not only agents started from a shell.
#[test]
fn an_agent_spawned_as_the_session_root_is_detected() {
    let daemon = start_daemon(60);
    let dir = std::env::temp_dir().join(format!("capyd-root-agent-{}", rand_suffix()));
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("fakeagent");
    std::fs::write(&fake, "#!/bin/sh\nprintf 'thinking'\nsleep 30\n").unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();

    let mut c = Client::connect(&daemon.socket);
    c.send(ClientMsg::SetAgents { agents: vec![capy_proto::AgentSpec { name: "fake".into(), matches: vec!["fakeagent".into()], prompts: vec![] }] });
    let spec = SpawnSpec { cwd: None, argv: vec![fake.display().to_string()], env: vec![], cols: 40, rows: 10 };
    c.send(ClientMsg::Spawn { req: 1, spec });
    let id = c.recv_until(|m| match m {
        DaemonMsg::Spawned { info, .. } => Some(info.id),
        _ => None,
    });
    let start = Instant::now();
    loop {
        assert!(start.elapsed() < Duration::from_secs(8), "root agent never detected");
        if let DaemonMsg::Agent { id: a, agent: Some(name), .. } = c.recv() {
            assert_eq!((a, name.as_str()), (id, "fake"));
            break;
        }
    }
    c.send(ClientMsg::Kill { id });
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sigterm_saves_agent_conversation_id_and_restores_scrollback() {
    let shared_dir = std::env::temp_dir().join(format!("capyd-shutdown-{}-{}", std::process::id(), rand_suffix()));
    let mut daemon = start_daemon_in(shared_dir.clone(), 60);

    let fake_dir = std::env::temp_dir().join(format!("capyd-fakeagy-{}", rand_suffix()));
    std::fs::create_dir_all(&fake_dir).unwrap();
    let fake = fake_dir.join("agy");
    std::fs::write(
        &fake,
        "#!/bin/sh\ntrap 'printf \"\\nResume with -c:\\nagy --conversation=ea76772b-dbb3-4faf-a83f-9ce3154b3c1d\\n\"; exit 0' INT\nprintf 'previous console line\\n'\nsleep 30\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();

    let mut c = Client::connect(&daemon.socket);
    let spec = SpawnSpec { cwd: None, argv: vec!["sh".into()], env: vec![], cols: 80, rows: 12 };
    c.send(ClientMsg::Spawn { req: 1, spec });
    let old_id = c.recv_until(|m| match m {
        DaemonMsg::Spawned { info, .. } => Some(info.id),
        _ => None,
    });
    c.send(ClientMsg::Input { id: old_id, bytes: format!("{}\r", fake.display()).into_bytes() });
    assert!(c.screen_contains(old_id, "previous console line"));
    c.recv_until(|m| matches!(m, DaemonMsg::Agent { id, agent: Some(ref a), .. } if id == old_id && a == "agy").then_some(()));
    drop(c);

    // Send SIGTERM to the test daemon (simulating OS shutdown).
    let pid = daemon.child.id() as libc::pid_t;
    unsafe { libc::kill(pid, libc::SIGTERM) };
    let status = daemon.child.wait().unwrap();
    assert!(status.success(), "daemon should exit cleanly on SIGTERM: {status:?}");

    let saved_json = std::fs::read_to_string(daemon.state_dir.join("sessions.json")).expect("sessions.json written");
    assert!(saved_json.contains("ea76772b-dbb3-4faf-a83f-9ce3154b3c1d"), "saved json: {saved_json}");
    assert!(daemon.state_dir.join(format!("{old_id}.ansi")).is_file(), "scrollback file written");

    // Start a fresh daemon pointing to the same state dir and restore the scrollback into a new session.
    // Prevent first Daemon's Drop from deleting `shared_dir` before the second daemon uses it.
    std::mem::forget(daemon);
    let daemon2 = start_daemon_in(shared_dir, 60);
    let mut c2 = Client::connect(&daemon2.socket);
    let restore_spec = SpawnSpec {
        cwd: None,
        argv: vec!["sh".into(), "-c".into(), "sleep 30".into()],
        env: vec![("CAPY_RESTORE_SESSION".into(), old_id.to_string())],
        cols: 80,
        rows: 12,
    };
    c2.send(ClientMsg::Spawn { req: 2, spec: restore_spec });
    let new_id = c2.recv_until(|m| match m {
        DaemonMsg::Spawned { info, .. } => Some(info.id),
        _ => None,
    });
    assert!(c2.screen_contains(new_id, "previous console line"));
    assert!(!daemon2.state_dir.join(format!("{old_id}.ansi")).exists(), "scrollback file consumed on restore");
    let _ = std::fs::remove_dir_all(fake_dir);
}

/// An OS shutdown signals every process of the session at once: shells and agents die while (or
/// before) capyd saves. Their agent, conversation ID and scrollback must survive that, as with
/// `pkill capyd`.
#[test]
fn shutdown_keeps_the_agent_of_a_terminal_that_died_first() {
    let shared_dir = std::env::temp_dir().join(format!("capyd-osdown-{}-{}", std::process::id(), rand_suffix()));
    let mut daemon = start_daemon_in(shared_dir.clone(), 60);
    let fake_dir = std::env::temp_dir().join(format!("capyd-fakeagy-os-{}", rand_suffix()));
    std::fs::create_dir_all(&fake_dir).unwrap();
    let fake = fake_dir.join("agy");
    std::fs::write(&fake, "#!/bin/sh\nprintf 'agent running\\n'\nsleep 5\n").unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let pid_file = fake_dir.join("shell.pid");
    let id = "0b7a6f3e-5d1c-4c2b-9e8f-7a6b5c4d3e2f";

    let mut c = Client::connect(&daemon.socket);
    let argv = vec!["sh".into(), "-c".into(), format!("echo $$ > '{}'; exec sh", pid_file.display())];
    c.send(ClientMsg::Spawn { req: 1, spec: SpawnSpec { cwd: None, argv, env: vec![], cols: 80, rows: 12 } });
    let session = c.recv_until(|m| match m {
        DaemonMsg::Spawned { info, .. } => Some(info.id),
        _ => None,
    });
    c.send(ClientMsg::Input { id: session, bytes: format!("{} --conversation={id}\r", fake.display()).into_bytes() });
    assert!(c.screen_contains(session, "agent running"));

    // Wait until the conversation ID was detected and saved by the regular tick.
    let sessions_json = daemon.state_dir.join("sessions.json");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !std::fs::read_to_string(&sessions_json).unwrap_or_default().contains(id) {
        assert!(std::time::Instant::now() < deadline, "conversation ID never detected");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    // The shell dies first, as in a shutdown; capyd gets its SIGTERM a moment later.
    let shell: libc::pid_t = std::fs::read_to_string(&pid_file).unwrap().trim().parse().unwrap();
    unsafe { libc::kill(shell, libc::SIGKILL) };
    c.recv_until(|m| matches!(m, DaemonMsg::Exited { id, .. } if id == session).then_some(()));
    std::thread::sleep(std::time::Duration::from_millis(1_500));
    unsafe { libc::kill(daemon.child.id() as libc::pid_t, libc::SIGTERM) };
    assert!(daemon.child.wait().unwrap().success());
    drop(c);

    let saved = std::fs::read_to_string(&sessions_json).unwrap();
    let scrollback = std::fs::read(daemon.state_dir.join(format!("{session}.ansi"))).unwrap_or_default();
    std::mem::drop(daemon);
    let _ = std::fs::remove_dir_all(&fake_dir);
    assert!(saved.contains(id) && saved.contains("\"agy\""), "lost on shutdown: {saved}");
    assert!(String::from_utf8_lossy(&scrollback).contains("agent running"), "scrollback lost on shutdown");
}

#[test]
fn stdio_bridge_spawns_daemon_and_session_survives_bridge_disconnect() {
    let dir = std::env::temp_dir().join(format!("capyd-stdio-{}-{}", std::process::id(), rand_suffix()));
    std::fs::create_dir_all(&dir).unwrap();
    let _cleanup = TempDir(dir.clone());
    let socket = dir.join("capyd.sock");
    let state_dir = dir.join("terminals");

    let spawn_bridge = || {
        Command::new(env!("CARGO_BIN_EXE_capyd"))
            .args([
                "--stdio",
                "--socket",
                socket.to_str().unwrap(),
                "--state-dir",
                state_dir.to_str().unwrap(),
                "--idle-exit-secs",
                "2",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };

    // Bridge 1 auto-spawns the detached capyd daemon and starts a session.
    let session_id = {
        let mut bridge = spawn_bridge();
        let mut stdin = bridge.stdin.take().unwrap();
        let mut stdout = BufReader::new(bridge.stdout.take().unwrap());
        write_msg(&mut stdin, &ClientMsg::Hello { version: PROTOCOL_VERSION, client: "stdio-test".into() }).unwrap();
        assert!(matches!(read_msg::<_, DaemonMsg>(&mut stdout).unwrap(), DaemonMsg::Welcome { .. }));
        write_msg(&mut stdin, &ClientMsg::Spawn { req: 1, spec: spawn_spec("printf 'ssh bridge ok'; sleep 30") }).unwrap();
        let id = loop {
            if let DaemonMsg::Spawned { req: 1, info } = read_msg(&mut stdout).unwrap() {
                break info.id;
            }
        };
        // Poll Frame until output appears (Dirty may arrive before Spawned due to coalescing).
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut saw_output = false;
        while Instant::now() < deadline {
            write_msg(&mut stdin, &ClientMsg::Frame { req: 10, id, full: true }).unwrap();
            let bytes = loop {
                if let DaemonMsg::Frame { req: 10, bytes, .. } = read_msg(&mut stdout).unwrap() {
                    break bytes;
                }
            };
            let frame = Frame::decode(&bytes).unwrap();
            if (0..frame.rows).filter_map(|r| frame.line_text(r)).any(|l| l.contains("ssh bridge ok")) {
                saw_output = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(saw_output, "bridge 1 never observed shell output");
        drop(stdin);
        drop(stdout);
        let _ = bridge.wait();
        id
    };

    // Bridge 2 reconnects to the still-living detached daemon and reattaches to the session.
    let mut bridge2 = spawn_bridge();
    let mut stdin2 = bridge2.stdin.take().unwrap();
    let mut stdout2 = BufReader::new(bridge2.stdout.take().unwrap());
    write_msg(&mut stdin2, &ClientMsg::Hello { version: PROTOCOL_VERSION, client: "stdio-test-2".into() }).unwrap();
    assert!(matches!(read_msg::<_, DaemonMsg>(&mut stdout2).unwrap(), DaemonMsg::Welcome { .. }));
    write_msg(&mut stdin2, &ClientMsg::Attach { req: 2, id: session_id }).unwrap();
    loop {
        if let DaemonMsg::Attached { req: 2, info } = read_msg(&mut stdout2).unwrap() {
            assert!(info.alive);
            break;
        }
    }
    write_msg(&mut stdin2, &ClientMsg::Frame { req: 3, id: session_id, full: true }).unwrap();
    let bytes = loop {
        if let DaemonMsg::Frame { req: 3, bytes, .. } = read_msg(&mut stdout2).unwrap() {
            break bytes;
        }
    };
    let frame = Frame::decode(&bytes).unwrap();
    assert!((0..frame.rows).filter_map(|r| frame.line_text(r)).any(|l| l.contains("ssh bridge ok")));

    write_msg(&mut stdin2, &ClientMsg::Kill { id: session_id }).unwrap();
    drop(stdin2);
    drop(stdout2);
    let _ = bridge2.wait();

    // Stop the detached test daemon cleanly via its pidfile.
    if let Ok(pid_str) = std::fs::read_to_string(dir.join("capyd.pid")) {
        if let Ok(pid) = pid_str.trim().parse::<libc::pid_t>() {
            unsafe { libc::kill(pid, libc::SIGTERM) };
        }
    }
}

#[test]
fn recovery_queries_work_over_protocol_v4() {
    let daemon = start_daemon(60);
    std::fs::create_dir_all(&daemon.state_dir).unwrap();
    std::fs::write(
        daemon.state_dir.join("sessions.json"),
        r#"[{"session_id":77,"cwd":"/tmp","agent":"claude","conversation_id":"conv-77","saved_unix":1000}]"#,
    )
    .unwrap();
    std::fs::write(daemon.state_dir.join("77.ansi"), b"saved output").unwrap();
    std::fs::write(daemon.state_dir.join("88.ansi"), b"solo scrollback").unwrap();

    let mut c = Client::connect(&daemon.socket);
    c.send(ClientMsg::SavedSession { req: 1, id: 77 });
    let saved = c.recv_until(|m| match m {
        DaemonMsg::SavedSession { req: 1, session } => Some(session),
        _ => None,
    });
    let saved = saved.expect("saved session 77");
    assert_eq!(saved.agent.as_deref(), Some("claude"));
    assert_eq!(saved.conversation_id.as_deref(), Some("conv-77"));
    assert!(saved.has_scrollback);

    c.send(ClientMsg::ClearSavedSession { id: 77 });
    c.send(ClientMsg::SavedSession { req: 2, id: 77 });
    let cleared = c.recv_until(|m| match m {
        DaemonMsg::SavedSession { req: 2, session } => Some(session),
        _ => None,
    });
    assert!(cleared.is_none());

    c.send(ClientMsg::ClearRecovery { req: 3 });
    let count = c.recv_until(|m| match m {
        DaemonMsg::ClearedRecovery { req: 3, count } => Some(count),
        _ => None,
    });
    assert!(count >= 1);
}

impl Client {
    fn spawn(&mut self, req: u64, script: &str) -> SessionId {
        self.send(ClientMsg::Spawn { req, spec: spawn_spec(script) });
        self.recv_until(|m| match m {
            DaemonMsg::Spawned { req: r, info } if r == req => Some(info.id),
            _ => None,
        })
    }

    fn attach(&mut self, req: u64, id: SessionId) {
        self.send(ClientMsg::Attach { req, id });
        self.recv_until(|m| matches!(m, DaemonMsg::Attached { req: r, .. } if r == req).then_some(()));
    }

    fn frame_text(&mut self, req: u64, id: SessionId, full: bool) -> String {
        self.send(ClientMsg::Frame { req, id, full });
        let bytes = self.recv_until(|m| match m {
            DaemonMsg::Frame { req: r, bytes, .. } if r == req => Some(bytes),
            _ => None,
        });
        let frame = Frame::decode(&bytes).unwrap();
        (0..frame.rows).filter_map(|r| frame.line_text(r)).collect::<Vec<_>>().join("\n")
    }

    fn size(&mut self, req: u64, id: SessionId) -> (u16, u16) {
        self.send(ClientMsg::List { req });
        let sessions = self.recv_until(|m| match m {
            DaemonMsg::Sessions { req: r, sessions } if r == req => Some(sessions),
            _ => None,
        });
        let info = sessions.into_iter().find(|s| s.id == id).expect("session listed");
        (info.cols, info.rows)
    }
}

fn wait_size(c: &mut Client, id: SessionId, want: (u16, u16)) {
    let mut req = 1000;
    wait_for(
        || {
            req += 1;
            c.size(req, id) == want
        },
        &format!("pty size {want:?}"),
    );
}

#[test]
fn two_clients_both_see_output_whoever_pulls_first() {
    let daemon = start_daemon(60);
    let mut a = Client::connect(&daemon.socket);
    let mut b = Client::connect(&daemon.socket);
    let id = a.spawn(1, "read go; printf 'hola-multi\n\n'; sleep 30");
    a.frame_text(2, id, true);
    b.attach(3, id);
    b.frame_text(4, id, true);

    a.send(ClientMsg::Input { id, bytes: b"\r".to_vec() });
    assert!(a.screen_contains(id, "hola-multi"));
    let text = b.frame_text(5, id, false);
    assert!(text.contains("hola-multi"), "second reader must not get an empty delta: {text:?}");
}

#[test]
fn a_client_that_did_not_read_last_gets_a_full_frame() {
    let daemon = start_daemon(60);
    let mut a = Client::connect(&daemon.socket);
    let mut b = Client::connect(&daemon.socket);
    let id = a.spawn(1, "printf 'keep-me\n\n'; sleep 30");
    assert!(a.screen_contains(id, "keep-me"));
    b.attach(2, id);
    assert!(b.frame_text(3, id, false).contains("keep-me"));
    b.send(ClientMsg::Detach { id });
    b.size(5, id); // round trip: the Detach is handled before `a` asks for its frame
    // Only `a` remains, but `b` read last: `a` must not get a delta built from `b`'s read.
    assert!(a.frame_text(4, id, false).contains("keep-me"));
}

#[test]
fn the_latest_client_to_interact_owns_the_pty_size() {
    let daemon = start_daemon(60);
    let mut a = Client::connect(&daemon.socket);
    let mut b = Client::connect(&daemon.socket);
    let id = a.spawn(1, "cat");
    a.send(ClientMsg::Resize { id, cols: 80, rows: 24 });
    wait_size(&mut a, id, (80, 24));

    b.attach(2, id);
    b.send(ClientMsg::Resize { id, cols: 120, rows: 40 });
    wait_size(&mut b, id, (120, 40));

    a.send(ClientMsg::Input { id, bytes: b"x".to_vec() });
    wait_size(&mut a, id, (80, 24));

    b.send(ClientMsg::Resize { id, cols: 100, rows: 30 });
    assert_eq!(b.size(50, id), (80, 24), "a resize from a client that is not active is only remembered");

    b.send(ClientMsg::Input { id, bytes: b"y".to_vec() });
    wait_size(&mut b, id, (100, 30));
}

#[test]
fn the_pty_size_falls_back_when_the_active_client_leaves() {
    let daemon = start_daemon(60);
    let mut a = Client::connect(&daemon.socket);
    let id = a.spawn(1, "cat");
    a.send(ClientMsg::Resize { id, cols: 80, rows: 24 });
    {
        let mut b = Client::connect(&daemon.socket);
        b.attach(2, id);
        b.send(ClientMsg::Resize { id, cols: 120, rows: 40 });
        wait_size(&mut b, id, (120, 40));
    }
    wait_size(&mut a, id, (80, 24));
}

#[test]
fn an_explicit_detach_restores_the_size_and_announces_it() {
    let daemon = start_daemon(60);
    let mut a = Client::connect(&daemon.socket);
    let mut b = Client::connect(&daemon.socket);
    let id = a.spawn(1, "cat");
    a.send(ClientMsg::Resize { id, cols: 80, rows: 24 });
    wait_size(&mut a, id, (80, 24));
    b.attach(2, id);
    b.send(ClientMsg::Resize { id, cols: 120, rows: 40 });
    wait_size(&mut b, id, (120, 40));
    a.frame_text(3, id, true);

    b.send(ClientMsg::Detach { id });
    a.recv_until(|m| matches!(m, DaemonMsg::Dirty { id: d } if d == id).then_some(()));
    assert_eq!(a.size(4, id), (80, 24));
}

#[test]
fn an_attach_without_a_size_does_not_freeze_resizes() {
    let daemon = start_daemon(60);
    let mut a = Client::connect(&daemon.socket);
    let mut b = Client::connect(&daemon.socket);
    let id = a.spawn(1, "cat");
    b.attach(2, id);
    a.send(ClientMsg::Resize { id, cols: 90, rows: 30 });
    wait_size(&mut a, id, (90, 30));
}

#[test]
fn asking_for_help_never_starts_a_daemon() {
    let dir = std::env::temp_dir().join(format!("capyd-help-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let socket = dir.join("capyd.sock");
    for flag in ["--help", "-h", "--version"] {
        let out = Command::new(env!("CARGO_BIN_EXE_capyd")).args(["--socket", socket.to_str().unwrap(), flag]).output().unwrap();
        assert!(out.status.success(), "{flag}");
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(if flag == "--version" { text.starts_with("capyd ") } else { text.contains("usage: capyd") }, "{flag}: {text}");
        assert!(!socket.exists(), "{flag} must not take the socket");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
