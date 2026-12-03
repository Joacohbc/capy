//! Transport-agnostic workspace RPC client: one connection at a time, request/response matching,
//! push-event routing, watch replay after reconnecting and fail2ban-safe automatic reconnect.
//!
//! Tauri-free so the connection invariants (single connect under concurrency, stale readers never
//! clobbering a newer connection, watches surviving a dropped link) are unit-tested here.

use std::any::Any;
use std::collections::HashMap;
use std::io::{BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crate::{read_msg, request_id, write_msg, Call, Reply, RpcId, RpcRequest, RpcResponse, WORKSPACE_RPC_VERSION};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const RECONNECT_FIRST_DELAY: Duration = Duration::from_millis(200);
const RECONNECT_MAX_DELAY: Duration = Duration::from_secs(10);

/// An open byte stream to a `capyd --workspace-stdio` worker. `guard` is dropped when the
/// connection is discarded (e.g. a wrapper that kills the `ssh` child process).
pub struct Connection {
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
    pub guard: Option<Box<dyn Any + Send>>,
    /// Turns a failed handshake into a better error, e.g. reading `ssh` stderr to tell an
    /// authentication failure (fatal) from a network blip (retryable).
    pub diagnose: Option<Box<dyn FnOnce(ConnectError) -> ConnectError + Send>>,
}

/// Why a connection attempt failed. `fatal` errors (authentication, host key) are never retried
/// automatically so a reconnect loop cannot trip `fail2ban` on the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectError {
    pub message: String,
    pub fatal: bool,
}

impl ConnectError {
    pub fn retryable(message: impl Into<String>) -> Self {
        Self { message: message.into(), fatal: false }
    }

    pub fn fatal(message: impl Into<String>) -> Self {
        Self { message: message.into(), fatal: true }
    }
}

pub trait Connector: Send + Sync + 'static {
    fn connect(&self) -> Result<Connection, ConnectError>;
}

/// Receives push events (`FsChanged`, `FileChanged`, `GitChanged`, `Search*`) and the client's
/// connection state changes.
pub trait EventSink: Send + Sync + 'static {
    fn event(&self, msg: RpcResponse);
    fn connection(&self, _state: LinkState) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    Connected,
    Reconnecting,
    Failed,
}

/// Last value of each stateful subscription, replayed on every new connection.
#[derive(Default)]
struct Subscriptions {
    dirs: Vec<String>,
    files: Vec<String>,
    git_roots: Vec<String>,
    polls: Vec<crate::poll::PollSpec>,
}

impl Subscriptions {
    /// Records `msg` if it is a subscription. Returns whether it was one.
    fn record(&mut self, msg: &RpcRequest) -> bool {
        match msg {
            RpcRequest::FsWatch { dirs } => self.dirs = dirs.clone(),
            RpcRequest::FileWatch { paths } => self.files = paths.clone(),
            RpcRequest::GitWatch { roots } => self.git_roots = roots.clone(),
            RpcRequest::Poll { specs } => self.polls = specs.clone(),
            _ => return false,
        }
        true
    }

    fn replay(&self) -> Vec<RpcRequest> {
        let mut out = Vec::new();
        if !self.dirs.is_empty() {
            out.push(RpcRequest::FsWatch { dirs: self.dirs.clone() });
        }
        if !self.files.is_empty() {
            out.push(RpcRequest::FileWatch { paths: self.files.clone() });
        }
        if !self.git_roots.is_empty() {
            out.push(RpcRequest::GitWatch { roots: self.git_roots.clone() });
        }
        if !self.polls.is_empty() {
            out.push(RpcRequest::Poll { specs: self.polls.clone() });
        }
        out
    }

    /// Changes may have happened while the link was down: tell every watcher to reload.
    fn missed_changes(&self) -> Vec<RpcResponse> {
        let mut out: Vec<RpcResponse> = self.dirs.iter().map(|dir| RpcResponse::FsChanged { dir: dir.clone() }).collect();
        out.extend(self.files.iter().map(|path| RpcResponse::FileChanged { path: path.clone() }));
        if !self.git_roots.is_empty() {
            out.push(RpcResponse::GitChanged);
        }
        out
    }

    fn is_empty(&self) -> bool {
        self.dirs.is_empty() && self.files.is_empty() && self.git_roots.is_empty() && self.polls.is_empty()
    }
}

struct Active {
    generation: u64,
    writer: Box<dyn Write + Send>,
    _guard: Option<Box<dyn Any + Send>>,
}

#[derive(Default)]
struct Link {
    active: Option<Active>,
    generation: u64,
    /// At least one connection succeeded: the next one is a reconnect.
    ever_connected: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct RpcClient {
    connector: Box<dyn Connector>,
    sink: Box<dyn EventSink>,
    /// Serializes connection attempts so concurrent callers open exactly one transport.
    connecting: Mutex<()>,
    /// Lock order: `link` before `pending`.
    link: Mutex<Link>,
    pending: Mutex<HashMap<RpcId, (u64, Sender<RpcResponse>)>>,
    subscriptions: Mutex<Subscriptions>,
    next_req: AtomicU64,
    closed: AtomicBool,
    reconnecting: AtomicBool,
    timeout: Duration,
}

impl RpcClient {
    pub fn new(connector: impl Connector, sink: impl EventSink) -> Arc<Self> {
        Self::with_timeout(connector, sink, DEFAULT_TIMEOUT)
    }

    pub fn with_timeout(connector: impl Connector, sink: impl EventSink, timeout: Duration) -> Arc<Self> {
        Arc::new(Self {
            connector: Box::new(connector),
            sink: Box::new(sink),
            connecting: Mutex::new(()),
            link: Mutex::new(Link::default()),
            pending: Mutex::new(HashMap::new()),
            subscriptions: Mutex::new(Subscriptions::default()),
            next_req: AtomicU64::new(1),
            closed: AtomicBool::new(false),
            reconnecting: AtomicBool::new(false),
            timeout,
        })
    }

    pub fn is_connected(&self) -> bool {
        lock(&self.link).active.is_some()
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        lock(&self.link).active = None;
        lock(&self.pending).clear();
    }

    pub fn ensure_connected(self: &Arc<Self>) -> Result<(), ConnectError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(ConnectError::fatal("worker remoto cerrado"));
        }
        let _one_at_a_time = lock(&self.connecting);
        if self.is_connected() {
            return Ok(());
        }
        let conn = self.connector.connect()?;
        let mut writer = conn.writer;
        let mut reader = BufReader::new(conn.reader);
        if let Err(e) = handshake(&mut reader, &mut writer) {
            drop(conn.guard);
            return Err(match conn.diagnose {
                Some(diagnose) => diagnose(e),
                None => e,
            });
        }

        let (replay, missed) = {
            let subs = lock(&self.subscriptions);
            (subs.replay(), subs.missed_changes())
        };
        for msg in &replay {
            write_msg(&mut writer, msg).map_err(|e| ConnectError::retryable(format!("error reenviando suscripciones: {e}")))?;
        }

        let (generation, reconnect) = {
            let mut link = lock(&self.link);
            if self.closed.load(Ordering::Acquire) {
                return Err(ConnectError::fatal("worker remoto cerrado"));
            }
            link.generation += 1;
            let reconnect = link.ever_connected;
            link.ever_connected = true;
            link.active = Some(Active { generation: link.generation, writer, _guard: conn.guard });
            (link.generation, reconnect)
        };

        let me = self.clone();
        std::thread::Builder::new()
            .name(format!("capy-rpc-reader-{generation}"))
            .spawn(move || me.read_loop(reader, generation))
            .map_err(|e| ConnectError::retryable(e.to_string()))?;

        self.sink.connection(LinkState::Connected);
        if reconnect {
            for msg in missed {
                self.sink.event(msg);
            }
        }
        Ok(())
    }

    fn read_loop(self: Arc<Self>, mut input: BufReader<Box<dyn Read + Send>>, generation: u64) {
        while let Ok(msg) = read_msg::<_, RpcResponse>(&mut input) {
            self.dispatch(msg);
        }
        if self.drop_generation(generation) && !self.closed.load(Ordering::Acquire) {
            self.spawn_reconnect();
        }
    }

    /// Forgets connection `generation` and fails its in-flight requests. Returns `false` when a
    /// newer connection already replaced it, which is then left untouched.
    fn drop_generation(&self, generation: u64) -> bool {
        let mut link = lock(&self.link);
        if link.active.as_ref().map(|a| a.generation) != Some(generation) {
            return false;
        }
        link.active = None;
        lock(&self.pending).retain(|_, (g, _)| *g != generation);
        true
    }

    fn dispatch(&self, msg: RpcResponse) {
        match request_id(&msg) {
            Some(req) => {
                if let Some((_, tx)) = lock(&self.pending).remove(&req) {
                    let _ = tx.send(msg);
                }
            }
            None => self.sink.event(msg),
        }
    }

    /// Keeps watches alive across a dropped link. Only runs when something is subscribed: the
    /// next request reconnects lazily otherwise.
    fn spawn_reconnect(self: &Arc<Self>) {
        if lock(&self.subscriptions).is_empty() {
            return;
        }
        if self.reconnecting.swap(true, Ordering::AcqRel) {
            return;
        }
        self.sink.connection(LinkState::Reconnecting);
        let me = self.clone();
        std::thread::spawn(move || {
            let mut delay = RECONNECT_FIRST_DELAY;
            loop {
                if me.closed.load(Ordering::Acquire) {
                    break;
                }
                match me.ensure_connected() {
                    Ok(()) => break,
                    Err(e) if e.fatal => {
                        me.sink.connection(LinkState::Failed);
                        break;
                    }
                    Err(_) => {
                        std::thread::sleep(delay);
                        delay = (delay * 2).min(RECONNECT_MAX_DELAY);
                    }
                }
            }
            me.reconnecting.store(false, Ordering::Release);
        });
    }

    /// Sends a message without waiting for a reply. Subscriptions are remembered and replayed
    /// after a reconnect even if this send fails.
    pub fn send(self: &Arc<Self>, msg: RpcRequest) -> Result<(), String> {
        lock(&self.subscriptions).record(&msg);
        self.ensure_connected().map_err(|e| e.message)?;
        self.write(&msg, None)
    }

    fn write(&self, msg: &RpcRequest, pending: Option<(RpcId, Sender<RpcResponse>)>) -> Result<(), String> {
        let mut link = lock(&self.link);
        let active = link.active.as_mut().ok_or("worker remoto desconectado")?;
        let generation = active.generation;
        if let Some((req, tx)) = pending {
            lock(&self.pending).insert(req, (generation, tx));
        }
        if let Err(e) = write_msg(&mut active.writer, msg) {
            link.active = None;
            lock(&self.pending).retain(|_, (g, _)| *g != generation);
            return Err(format!("error enviando al worker remoto: {e}"));
        }
        Ok(())
    }

    /// Runs one workspace operation remotely (see `ops::RemoteWorkspace`).
    pub fn call(self: &Arc<Self>, call: Call) -> Result<Reply, String> {
        let name = call.name();
        match self.request(|req| RpcRequest::Call { req, call })? {
            RpcResponse::Reply { reply, .. } => Ok(reply),
            other => Err(format!("respuesta inesperada del servidor remoto a {name}: {other:?}")),
        }
    }

    pub fn request(self: &Arc<Self>, build: impl FnOnce(RpcId) -> RpcRequest) -> Result<RpcResponse, String> {
        self.ensure_connected().map_err(|e| e.message)?;
        let req = self.next_req.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.write(&build(req), Some((req, tx)))?;
        match rx.recv_timeout(self.timeout) {
            Ok(RpcResponse::Error { message, .. }) => Err(message),
            Ok(msg) => Ok(msg),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err("se perdió la conexión con el servidor remoto".into()),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                lock(&self.pending).remove(&req);
                Err("el servidor remoto no respondió a tiempo".into())
            }
        }
    }
}

fn handshake<R: Read>(reader: &mut R, writer: &mut Box<dyn Write + Send>) -> Result<(), ConnectError> {
    write_msg(writer, &RpcRequest::Hello { version: WORKSPACE_RPC_VERSION })
        .map_err(|e| ConnectError::retryable(format!("no se pudo saludar al worker remoto: {e}")))?;
    match read_msg::<_, RpcResponse>(reader) {
        Ok(RpcResponse::Welcome { .. }) => Ok(()),
        // A version mismatch will not fix itself by retrying: reinstalling `capyd` does.
        Ok(RpcResponse::Error { message, .. }) => Err(ConnectError::fatal(format!("el worker remoto rechazó la conexión: {message}"))),
        Ok(other) => Err(ConnectError::fatal(format!("respuesta inesperada del worker remoto: {other:?}"))),
        Err(e) => Err(ConnectError::retryable(format!("el worker remoto no respondió al saludo: {e}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::AtomicUsize;
    use std::time::Instant;

    /// Connects to an in-process `serve_stdio` worker over a socket pair, keeping the worker-side
    /// stream so tests can cut the link.
    #[derive(Clone, Default)]
    struct InProcess {
        connects: Arc<AtomicUsize>,
        server_ends: Arc<Mutex<Vec<UnixStream>>>,
        fail_fatal: Arc<AtomicBool>,
        slow: Duration,
    }

    impl InProcess {
        fn cut_link(&self) {
            for s in lock(&self.server_ends).drain(..) {
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
        }
    }

    impl Connector for InProcess {
        fn connect(&self) -> Result<Connection, ConnectError> {
            self.connects.fetch_add(1, Ordering::SeqCst);
            if self.fail_fatal.load(Ordering::SeqCst) {
                return Err(ConnectError::fatal("autenticación SSH rechazada"));
            }
            std::thread::sleep(self.slow);
            let (client, server) = UnixStream::pair().map_err(|e| ConnectError::retryable(e.to_string()))?;
            lock(&self.server_ends).push(server.try_clone().unwrap());
            let server_reader = server.try_clone().unwrap();
            std::thread::spawn(move || crate::server::serve_stdio(server_reader, server));
            Ok(Connection {
                reader: Box::new(client.try_clone().unwrap()),
                writer: Box::new(client),
                guard: None,
                diagnose: None,
            })
        }
    }

    #[derive(Clone, Default)]
    struct Recorder {
        events: Arc<Mutex<Vec<RpcResponse>>>,
        states: Arc<Mutex<Vec<LinkState>>>,
    }

    impl EventSink for Recorder {
        fn event(&self, msg: RpcResponse) {
            lock(&self.events).push(msg);
        }
        fn connection(&self, state: LinkState) {
            lock(&self.states).push(state);
        }
    }

    fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
        let start = Instant::now();
        while !cond() {
            assert!(start.elapsed() < Duration::from_secs(10), "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn tmp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("capy-rpc-client-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fs_changed_for(events: &Mutex<Vec<RpcResponse>>, dir: &str) -> usize {
        lock(events).iter().filter(|e| matches!(e, RpcResponse::FsChanged { dir: d } if d == dir)).count()
    }

    #[test]
    fn concurrent_callers_open_a_single_connection() {
        let connector = InProcess { slow: Duration::from_millis(150), ..Default::default() };
        let client = RpcClient::new(connector.clone(), Recorder::default());
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let c = client.clone();
                std::thread::spawn(move || c.call(Call::GhAvailable {}).map(|_| ()))
            })
            .collect();
        for h in handles {
            h.join().unwrap().unwrap();
        }
        assert_eq!(connector.connects.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn stale_reader_never_drops_a_newer_connection() {
        let client = RpcClient::new(InProcess::default(), Recorder::default());
        client.ensure_connected().unwrap();
        let first = lock(&client.link).generation;
        lock(&client.link).active = None;
        client.ensure_connected().unwrap();

        assert!(!client.drop_generation(first), "an old generation must not close the new link");
        assert!(client.is_connected());
        client.call(Call::GhAvailable {}).unwrap();
    }

    #[test]
    fn watches_survive_a_dropped_link_and_report_missed_changes() {
        let dir = tmp_dir("watch");
        let dir_s = dir.to_string_lossy().into_owned();
        let connector = InProcess::default();
        let sink = Recorder::default();
        let client = RpcClient::new(connector.clone(), sink.clone());
        client.send(RpcRequest::FsWatch { dirs: vec![dir_s.clone()] }).unwrap();

        connector.cut_link();
        wait_until("automatic reconnect", || connector.connects.load(Ordering::SeqCst) == 2 && client.is_connected());
        wait_until("missed-change event after reconnect", || fs_changed_for(&sink.events, &dir_s) >= 1);
        assert!(lock(&sink.states).contains(&LinkState::Reconnecting));

        let before = fs_changed_for(&sink.events, &dir_s);
        std::fs::write(dir.join("new.txt"), "hi").unwrap();
        wait_until("watch replayed on the new worker", || fs_changed_for(&sink.events, &dir_s) > before);
        client.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fatal_errors_stop_automatic_reconnect() {
        let connector = InProcess::default();
        let sink = Recorder::default();
        let client = RpcClient::new(connector.clone(), sink.clone());
        let dir = tmp_dir("fatal");
        client.send(RpcRequest::FsWatch { dirs: vec![dir.to_string_lossy().into_owned()] }).unwrap();

        connector.fail_fatal.store(true, Ordering::SeqCst);
        connector.cut_link();
        wait_until("reconnect gives up", || lock(&sink.states).contains(&LinkState::Failed));
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(connector.connects.load(Ordering::SeqCst), 2, "auth failures must never be retried in a loop");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lost_link_fails_pending_requests_fast() {
        let connector = InProcess::default();
        let client = RpcClient::with_timeout(connector.clone(), Recorder::default(), Duration::from_secs(20));
        client.ensure_connected().unwrap();
        let generation = lock(&client.link).generation;
        let (tx, rx) = mpsc::channel();
        lock(&client.pending).insert(999, (generation, tx));
        connector.cut_link();
        let start = Instant::now();
        assert!(matches!(rx.recv_timeout(Duration::from_secs(5)), Err(mpsc::RecvTimeoutError::Disconnected)));
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn subscriptions_keep_only_the_latest_value() {
        let mut subs = Subscriptions::default();
        assert!(subs.record(&RpcRequest::FsWatch { dirs: vec!["/a".into()] }));
        assert!(subs.record(&RpcRequest::FsWatch { dirs: vec!["/b".into()] }));
        assert!(subs.record(&RpcRequest::GitWatch { roots: vec![] }));
        assert!(!subs.record(&RpcRequest::SearchCancel));
        let replay = subs.replay();
        assert_eq!(replay.len(), 1);
        assert!(matches!(&replay[0], RpcRequest::FsWatch { dirs } if dirs == &vec!["/b".to_owned()]));
    }
}
