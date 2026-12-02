//! Push-based sampling. The client subscribes once to what it wants to watch (a [`PollSpec`]);
//! the workspace samples it on its own schedule, next to the data, and pushes a result only
//! when it changed. Replaces UI-driven polling, where every window and every reconnect added
//! its own stream of round trips and a slow command could stack copies of itself.
//!
//! Used by `capyd --workspace-stdio` on SSH hosts and by the UI for this machine.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::Child;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::{Call, Reply, Workspace};

/// No subscription samples faster than this, whatever it asks for.
pub const MIN_EVERY: Duration = Duration::from_secs(1);
/// After a wake event, wait this long for more before sampling, so a burst (`docker compose up`)
/// costs one sample.
pub const WAKE_DEBOUNCE: Duration = Duration::from_millis(300);
pub const MAX_SUBSCRIPTIONS: usize = 64;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PollSpec {
    /// Unique per subscriber, echoed in every push.
    pub key: String,
    /// What to sample. Only read-style calls are accepted (see [`pollable`]).
    pub call: Call,
    pub every_ms: u32,
    /// Optional long-running command whose output lines trigger an early sample
    /// (e.g. `docker events`), so changes show at once while the interval stays long.
    pub wake: Option<Vec<String>>,
}

/// Calls a subscription may sample: no writes, no destructive git actions.
pub fn pollable(call: &Call) -> bool {
    matches!(call, Call::Exec { .. } | Call::SysSnapshot {} | Call::SysPorts {})
}

pub type PollResult = Result<Reply, String>;
pub type Emit = Arc<dyn Fn(&str, PollResult) + Send + Sync>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
struct Flags {
    stop: bool,
    wake: bool,
}

#[derive(Default)]
struct Signal {
    flags: Mutex<Flags>,
    cv: Condvar,
}

impl Signal {
    fn stop(&self) {
        lock(&self.flags).stop = true;
        self.cv.notify_all();
    }

    fn wake(&self) {
        lock(&self.flags).wake = true;
        self.cv.notify_all();
    }

    fn stopped(&self) -> bool {
        lock(&self.flags).stop
    }

    /// Sleeps until the next sample is due. Returns `false` once stopped.
    fn wait(&self, every: Duration) -> bool {
        let deadline = Instant::now() + every;
        let mut flags = lock(&self.flags);
        loop {
            if flags.stop {
                return false;
            }
            if flags.wake {
                flags.wake = false;
                drop(flags);
                return self.debounce();
            }
            let now = Instant::now();
            if now >= deadline {
                return true;
            }
            flags = self.cv.wait_timeout(flags, deadline - now).map(|(g, _)| g).unwrap_or_else(|e| e.into_inner().0);
        }
    }

    fn debounce(&self) -> bool {
        let until = Instant::now() + WAKE_DEBOUNCE;
        let mut flags = lock(&self.flags);
        while !flags.stop {
            let now = Instant::now();
            if now >= until {
                flags.wake = false;
                return true;
            }
            flags = self.cv.wait_timeout(flags, until - now).map(|(g, _)| g).unwrap_or_else(|e| e.into_inner().0);
        }
        false
    }
}

struct Running {
    /// Encoded spec, to tell an unchanged resubscription from a changed one.
    spec: Vec<u8>,
    signal: Arc<Signal>,
}

pub struct Poller {
    workspace: Arc<dyn Workspace>,
    emit: Emit,
    running: Mutex<HashMap<String, Running>>,
    min_every: Duration,
}

impl Poller {
    pub fn new(workspace: Arc<dyn Workspace>, emit: Emit) -> Self {
        Self::with_min_every(workspace, emit, MIN_EVERY)
    }

    pub fn with_min_every(workspace: Arc<dyn Workspace>, emit: Emit, min_every: Duration) -> Self {
        Self { workspace, emit, running: Mutex::new(HashMap::new()), min_every }
    }

    /// Replaces the whole set of subscriptions: unchanged ones keep running (and do not push
    /// again), removed ones stop, new ones start and push their first sample.
    pub fn set(&self, specs: Vec<PollSpec>) {
        let mut wanted: HashMap<String, (Vec<u8>, PollSpec)> = HashMap::new();
        for spec in specs.into_iter().take(MAX_SUBSCRIPTIONS) {
            let encoded = postcard::to_stdvec(&spec).unwrap_or_default();
            wanted.insert(spec.key.clone(), (encoded, spec));
        }
        let mut running = lock(&self.running);
        running.retain(|key, r| {
            let keep = wanted.get(key).is_some_and(|(encoded, _)| *encoded == r.spec);
            if !keep {
                r.signal.stop();
            }
            keep
        });
        for (key, (encoded, spec)) in wanted {
            if running.contains_key(&key) {
                continue;
            }
            if !pollable(&spec.call) {
                (self.emit)(&key, Err(format!("no se puede observar {}", spec.call.name())));
                continue;
            }
            let signal = Arc::new(Signal::default());
            running.insert(key, Running { spec: encoded, signal: signal.clone() });
            let workspace = self.workspace.clone();
            let emit = self.emit.clone();
            let min_every = self.min_every;
            std::thread::Builder::new()
                .name(format!("capy-poll-{}", spec.key))
                .spawn(move || sample_loop(&*workspace, &emit, spec, &signal, min_every))
                .ok();
        }
    }

    pub fn active(&self) -> usize {
        lock(&self.running).len()
    }
}

impl Drop for Poller {
    fn drop(&mut self) {
        for r in lock(&self.running).values() {
            r.signal.stop();
        }
    }
}

fn sample_loop(workspace: &dyn Workspace, emit: &Emit, spec: PollSpec, signal: &Arc<Signal>, min_every: Duration) {
    let every = Duration::from_millis(u64::from(spec.every_ms)).max(min_every);
    // Spawned from this thread so it dies with it (`PR_SET_PDEATHSIG`) as well as on stop.
    let mut waker = spec.wake.as_deref().and_then(|argv| spawn_waker(argv, signal.clone()));
    let mut last: Option<Vec<u8>> = None;
    loop {
        if signal.stopped() {
            break;
        }
        let result = spec.call.clone().run(workspace);
        let encoded = postcard::to_stdvec(&result).unwrap_or_default();
        if last.as_ref() != Some(&encoded) {
            last = Some(encoded);
            emit(&spec.key, result);
        }
        if !signal.wait(every) {
            break;
        }
    }
    if let Some(child) = waker.as_mut() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn spawn_waker(argv: &[String], signal: Arc<Signal>) -> Option<Child> {
    let program = capy_core::exec::resolve_program(argv.first()?)?;
    let mut child = capy_core::exec::command(&program, &argv[1..]).spawn().ok()?;
    let out = child.stdout.take()?;
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines() {
            if line.is_err() {
                break;
            }
            signal.wake();
        }
    });
    Some(child)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::LocalWorkspace;

    type Pushes = Arc<Mutex<Vec<(String, PollResult)>>>;

    fn poller(min_every: Duration) -> (Poller, Pushes) {
        let pushes: Pushes = Arc::default();
        let sink = pushes.clone();
        let emit: Emit = Arc::new(move |key, result| lock(&sink).push((key.to_owned(), result)));
        (Poller::with_min_every(Arc::new(LocalWorkspace::new(Duration::from_secs(5))), emit, min_every), pushes)
    }

    fn cat(key: &str, path: &std::path::Path, every_ms: u32, wake: Option<Vec<String>>) -> PollSpec {
        PollSpec {
            key: key.into(),
            call: Call::Exec { argv: vec!["cat".into(), path.to_string_lossy().into_owned()], cwd: None },
            every_ms,
            wake,
        }
    }

    fn stdout(result: &PollResult) -> String {
        match result {
            Ok(Reply::Exec(r)) => r.stdout.clone(),
            other => panic!("unexpected {other:?}"),
        }
    }

    fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
        let start = Instant::now();
        while !cond() {
            assert!(start.elapsed() < Duration::from_secs(10), "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn tmp_file(name: &str, text: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("capy-poll-{name}-{}", std::process::id()));
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn pushes_only_when_the_sample_changes() {
        let file = tmp_file("change", "a");
        let (poller, pushes) = poller(Duration::from_millis(20));
        poller.set(vec![cat("k", &file, 20, None)]);
        wait_for("first sample", || lock(&pushes).len() == 1);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(lock(&pushes).len(), 1, "identical samples must not be pushed");
        std::fs::write(&file, "b").unwrap();
        wait_for("changed sample", || lock(&pushes).len() == 2);
        assert_eq!(stdout(&lock(&pushes)[1].1), "b");
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn set_keeps_unchanged_subscriptions_and_stops_removed_ones() {
        let file = tmp_file("set", "x");
        let (poller, pushes) = poller(Duration::from_millis(20));
        poller.set(vec![cat("a", &file, 20, None), cat("b", &file, 20, None)]);
        wait_for("both", || lock(&pushes).len() == 2);
        poller.set(vec![cat("a", &file, 20, None)]);
        assert_eq!(poller.active(), 1);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(lock(&pushes).len(), 2, "re-setting an unchanged spec must not resample-push");
        poller.set(Vec::new());
        assert_eq!(poller.active(), 0);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn a_wake_command_triggers_an_early_sample() {
        let file = tmp_file("wake", "1");
        let flag = tmp_file("wake-flag", "");
        let (poller, pushes) = poller(Duration::from_millis(20));
        // Interval far away; the waker prints a line once the flag file has content.
        let script = format!("while [ ! -s '{}' ]; do sleep 0.05; done; echo changed; sleep 30", flag.display());
        poller.set(vec![cat("k", &file, 60_000, Some(vec!["sh".into(), "-c".into(), script]))]);
        wait_for("first sample", || lock(&pushes).len() == 1);
        std::fs::write(&file, "2").unwrap();
        std::fs::write(&flag, "go").unwrap();
        wait_for("sample after wake", || lock(&pushes).len() == 2);
        assert_eq!(stdout(&lock(&pushes)[1].1), "2");
        drop(poller);
        let _ = std::fs::remove_file(file);
        let _ = std::fs::remove_file(flag);
    }

    #[test]
    fn writes_are_never_pollable() {
        let (poller, pushes) = poller(MIN_EVERY);
        poller.set(vec![PollSpec { key: "bad".into(), call: Call::FsTrash { path: "/tmp/x".into() }, every_ms: 1000, wake: None }]);
        assert_eq!(poller.active(), 0);
        assert!(matches!(&lock(&pushes)[0], (k, Err(_)) if k == "bad"));
        assert!(pollable(&Call::SysPorts {}) && !pollable(&Call::GitPush { root: "/".into() }));
    }
}
