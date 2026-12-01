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
    std::fs::create_dir_all(&dir).unwrap();
    let socket = dir.join("capyd.sock");
    let child = Command::new(env!("CARGO_BIN_EXE_capyd"))
        .args(["--socket", socket.to_str().unwrap(), "--idle-exit-secs", &idle_exit_secs.to_string()])
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_for(|| socket.exists(), "socket");
    Daemon { child, socket, _dir: TempDir(dir) }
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
