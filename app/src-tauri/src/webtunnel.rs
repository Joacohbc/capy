//! Remote access to the capy-web this desktop started (D47): `tailscale serve` (HTTPS inside the
//! tailnet) or the user's named Cloudflare Tunnel, checked to be behind Cloudflare Access. Each
//! tunnel is a child that dies with this window and is stopped with capy-web. The parsing and the
//! argv live in `capy_core::tunnel`.

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use capy_core::exec::{resolve_program, run};
use capy_core::tunnel::{self, AccessCheck, CloudflaredLine, ServeLine};
use serde::Serialize;
use tauri::State;

use crate::webserve::{web_serve_status, WebServer};

const SERVE_TIMEOUT: Duration = Duration::from_secs(20);
const CLOUDFLARED_TIMEOUT: Duration = Duration::from_secs(30);
const DETECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Tries of the Access probe while the hostname is not reachable yet, two seconds apart.
const PROBE_TRIES: u32 = 4;
/// Longest output line kept from a tunnel; the rest of the line is dropped.
const MAX_LINE: usize = 4096;
/// Output lines kept to explain a failure.
const TAIL_LINES: usize = 8;
/// How long stopping a tunnel waits for it to exit, so the next one can take the same port.
const STOP_WAIT: Duration = Duration::from_secs(3);

/// What the dialog shows for a tunnel.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum TunnelStatus {
    /// Up: `url` carries capy-web's token. `protected` says whether Cloudflare Access answered
    /// in front of it (always `None` for Tailscale, which is tailnet-only).
    #[serde(rename_all = "camelCase")]
    Ready { kind: String, url: String, protected: Option<bool> },
    /// Tailscale: HTTPS/Serve must be enabled in the tailnet at `url`.
    NeedsEnable { url: String },
    /// Tailscale: the user is not the operator (`sudo tailscale set --operator=$USER`).
    NeedsOperator,
    /// Cloudflare: `cloudflared tunnel login` missing.
    NeedsLogin,
    /// Cloudflare: no such tunnel in the account.
    NotFound,
    /// Cloudflare: the hostname does not point at the tunnel (`cloudflared tunnel route dns`).
    NotRouted,
    /// Cloudflare: the hostname did not answer (DNS not propagated yet, no network).
    Unreachable,
    /// Cloudflare: the hostname answers without Cloudflare Access. The tunnel was stopped; it
    /// runs only if the user starts it again with `allowOpen`.
    Unprotected,
}

/// A tunnel child: killed with `signal`, and with this process (`PR_SET_PDEATHSIG`).
struct Child {
    pid: i32,
    exited: Arc<AtomicBool>,
    signal: i32,
}

impl Child {
    fn stop(&self) {
        if !self.exited.load(Ordering::SeqCst) {
            // SAFETY: plain kill(2) on the child we spawned and still wait on.
            unsafe { libc::kill(self.pid, self.signal) };
        }
    }

    /// Stops it and waits up to `wait` for it to exit.
    fn stop_and_wait(&self, wait: Duration) {
        self.stop();
        let deadline = Instant::now() + wait;
        while !self.exited.load(Ordering::SeqCst) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// A tunnel nobody holds any more must not keep forwarding capy-web.
impl Drop for Child {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Running {
    child: Child,
    status: TunnelStatus,
    /// The capy-web URL (with its per-run token) this tunnel serves.
    web_url: String,
}

#[derive(Default)]
struct Inner {
    slot: Mutex<Option<Running>>,
    /// Bumped by every stop: a start that began before it must not keep its tunnel.
    generation: AtomicU64,
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(running) = self.slot.get_mut().ok().and_then(Option::take) {
            running.child.stop();
        }
    }
}

/// The tunnel in front of capy-web. Cloned into capy-web's waiter thread, which stops it when
/// that capy-web exits.
#[derive(Default, Clone)]
pub struct WebTunnel(Arc<Inner>);

impl WebTunnel {
    fn slot(&self) -> std::sync::MutexGuard<'_, Option<Running>> {
        self.0.slot.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Stops the tunnel, and any start still in flight, and waits for it to exit. Blocking.
    pub fn stop(&self) {
        self.0.generation.fetch_add(1, Ordering::SeqCst);
        let running = self.slot().take();
        if let Some(running) = running {
            running.child.stop_and_wait(STOP_WAIT);
        }
    }

    /// Stops the tunnel if it serves the capy-web at `web_url` (that capy-web has exited).
    pub fn stop_for(&self, web_url: &str) {
        let mut slot = self.slot();
        if slot.as_ref().is_some_and(|r| r.web_url == web_url) {
            self.0.generation.fetch_add(1, Ordering::SeqCst);
            if let Some(running) = slot.take() {
                running.child.stop();
            }
        }
    }

    /// Stops what runs and returns the generation a new start belongs to.
    fn begin(&self) -> u64 {
        self.stop();
        self.0.generation.load(Ordering::SeqCst)
    }

    /// Keeps a tunnel that came up, unless a stop happened since `begin` (then it is stopped).
    fn keep(&self, generation: u64, running: Running) -> Result<(), String> {
        let mut slot = self.slot();
        if self.0.generation.load(Ordering::SeqCst) != generation {
            drop(slot);
            running.child.stop();
            return Err("se canceló el túnel: capy-web se detuvo o se eligió otro acceso".into());
        }
        if let Some(old) = slot.replace(running) {
            old.child.stop();
        }
        Ok(())
    }
}

/// Spawns `program args` in a thread that lives exactly as long as the child (PR_SET_PDEATHSIG
/// fires when the spawning thread ends) and sends every output line, stdout and stderr, to the
/// returned channel; it closes when the child exits.
fn spawn(program: PathBuf, args: Vec<String>, signal: i32) -> Result<(Child, mpsc::Receiver<String>), String> {
    let name = program.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut cmd = Command::new(&program);
    cmd.args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.current_dir(std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_dir()).unwrap_or_else(|| PathBuf::from("/")));
    capy_core::env::scrub_agent_markers(&mut cmd);
    // SAFETY: prctl is async-signal-safe; it only asks the kernel to stop the tunnel with us.
    unsafe {
        cmd.pre_exec(move || {
            libc::prctl(libc::PR_SET_PDEATHSIG, signal);
            Ok(())
        });
    }
    let exited = Arc::new(AtomicBool::new(false));
    let done = exited.clone();
    let (lines_tx, lines_rx) = mpsc::channel();
    let (pid_tx, pid_rx) = mpsc::channel();
    std::thread::Builder::new()
        .name(format!("tunnel-{name}"))
        .spawn(move || {
            let mut child = match cmd.spawn() {
                Ok(child) => child,
                Err(e) => {
                    done.store(true, Ordering::SeqCst);
                    let _ = pid_tx.send(Err(format!("no se pudo iniciar {name}: {e}")));
                    return;
                }
            };
            let _ = pid_tx.send(Ok(child.id() as i32));
            // Both pipes are drained to the end so the tunnel never blocks on a full one.
            let readers: Vec<_> = [child.stdout.take().map(|o| Box::new(o) as Box<dyn Read + Send>), child.stderr.take().map(|e| Box::new(e) as Box<dyn Read + Send>)]
                .into_iter()
                .flatten()
                .map(|pipe| {
                    let tx = lines_tx.clone();
                    std::thread::spawn(move || {
                        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                            let mut line = line;
                            if line.len() > MAX_LINE {
                                let mut end = MAX_LINE;
                                while !line.is_char_boundary(end) {
                                    end -= 1;
                                }
                                line.truncate(end);
                            }
                            let _ = tx.send(line);
                        }
                    })
                })
                .collect();
            drop(lines_tx);
            // Exited means the process ended, not its pipes: a grandchild may keep them open.
            let _ = child.wait();
            done.store(true, Ordering::SeqCst);
            drop(readers);
        })
        .map_err(|e| e.to_string())?;
    let pid = pid_rx.recv().map_err(|e| e.to_string())??;
    Ok((Child { pid, exited, signal }, lines_rx))
}

/// Reads lines until `decide` returns a value, the child exits or `timeout` passes; on the last
/// two, the error carries the last lines it printed.
fn wait_for<T>(rx: &mpsc::Receiver<String>, timeout: Duration, mut decide: impl FnMut(&str) -> Option<T>) -> Result<T, String> {
    let deadline = Instant::now() + timeout;
    let mut tail: Vec<String> = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(line) => {
                if let Some(found) = decide(&line) {
                    return Ok(found);
                }
                if !line.trim().is_empty() {
                    tail.push(line.trim().to_owned());
                    if tail.len() > TAIL_LINES {
                        tail.remove(0);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => return Err(format!("no respondió en {} s", timeout.as_secs())),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(tail.last().cloned().unwrap_or_else(|| "terminó sin decir por qué".into()));
            }
        }
    }
}

pub(crate) fn detect_tailscale() -> Option<tunnel::TailscaleInfo> {
    resolve_program("tailscale")?;
    let out = run(&["tailscale".into(), "status".into(), "--json".into()], None, DETECT_TIMEOUT).ok()?;
    Some(tunnel::parse_tailscale_status(&out.stdout))
}

fn detect_cloudflared() -> Option<tunnel::CloudflaredInfo> {
    resolve_program("cloudflared")?;
    let argv: Vec<String> = ["cloudflared", "tunnel", "list", "-o", "json"].iter().map(|s| s.to_string()).collect();
    Some(match run(&argv, None, DETECT_TIMEOUT) {
        Ok(out) if out.code == Some(0) => tunnel::CloudflaredInfo { logged_in: true, tunnels: tunnel::parse_tunnel_list(&out.stdout) },
        _ => tunnel::CloudflaredInfo::default(),
    })
}

/// Which of Tailscale and cloudflared this machine has, and in what state.
#[tauri::command]
pub async fn web_access_detect() -> Result<tunnel::AccessDetect, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let ts = std::thread::spawn(detect_tailscale);
        let cloudflared = detect_cloudflared();
        tunnel::AccessDetect { tailscale: ts.join().ok().flatten(), cloudflared }
    })
    .await
    .map_err(|e| e.to_string())
}

fn start_tailscale(port: u16, token: &str) -> Result<(Child, TunnelStatus), String> {
    let info = detect_tailscale().ok_or("Tailscale no está instalado")?;
    let dns_name = info.dns_name.filter(|_| info.running).ok_or("Tailscale no está conectado (tailscale up)")?;
    let program = resolve_program("tailscale").ok_or("Tailscale no está instalado")?;
    // SIGINT, like Ctrl+C: tailscale serve removes its foreground config on the way out.
    let (child, rx) = spawn(program, tunnel::tailscale_serve_args(port), libc::SIGINT)?;
    let found = wait_for(&rx, SERVE_TIMEOUT, |line| match tunnel::parse_serve_line(line, &dns_name) {
        ServeLine::Ready(url) => Some(TunnelStatus::Ready { kind: "tailscale".into(), url: tunnel::remote_url(&url, token), protected: None }),
        ServeLine::NeedsEnable(url) => Some(TunnelStatus::NeedsEnable { url }),
        ServeLine::NeedsOperator => Some(TunnelStatus::NeedsOperator),
        ServeLine::Other => None,
    });
    match found {
        Ok(status) => Ok((child, status)),
        Err(why) => {
            child.stop();
            Err(format!("tailscale serve: {why}"))
        }
    }
}

/// Asks `host` for `path` until it answers through Cloudflare (Access login or capy-web).
fn probe_path(host: &str, path: &str) -> Result<AccessCheck, String> {
    let mut argv = vec!["curl".to_string()];
    argv.extend(tunnel::access_probe_args(host, path)?);
    let mut last = AccessCheck::Unreachable;
    for attempt in 0..PROBE_TRIES {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(2));
        }
        let out = run(&argv, None, Duration::from_secs(15))?;
        last = tunnel::classify_access(&out.stdout, host);
        if matches!(last, AccessCheck::Protected | AccessCheck::Open) {
            break;
        }
    }
    Ok(last)
}

/// Protected only if every capy-web path is behind Access; open if any one is reachable.
fn probe_access(host: &str) -> Result<AccessCheck, String> {
    let mut result = AccessCheck::Protected;
    for path in tunnel::ACCESS_PROBE_PATHS {
        match probe_path(host, path)? {
            AccessCheck::Protected => {}
            other => {
                result = other;
                if result == AccessCheck::Open {
                    break;
                }
            }
        }
    }
    Ok(result)
}

/// A private folder (0700) with the ingress file for `cloudflared`; removed once it has read it.
fn write_ingress(host: &str, port: u16) -> Result<PathBuf, String> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let mut nonce = [0u8; 8];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut nonce)).map_err(|e| e.to_string())?;
    let dir = std::env::temp_dir().join(format!("capy-cloudflared-{}", nonce.iter().map(|b| format!("{b:02x}")).collect::<String>()));
    std::fs::DirBuilder::new().mode(0o700).create(&dir).map_err(|e| format!("no se pudo preparar cloudflared: {e}"))?;
    let path = dir.join("config.yml");
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .and_then(|mut f| f.write_all(tunnel::cloudflared_config(host, port).map_err(std::io::Error::other)?.as_bytes()));
    if let Err(e) = written {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(format!("no se pudo preparar cloudflared: {e}"));
    }
    Ok(path)
}

fn start_cloudflare(port: u16, token: &str, name: &str, host: &str, allow_open: bool) -> Result<(Child, TunnelStatus), String> {
    tunnel::validate_tunnel_name(name)?;
    tunnel::validate_hostname(host)?;
    let program = resolve_program("cloudflared").ok_or("cloudflared no está instalado")?;
    let config = write_ingress(host, port)?;
    let spawned = spawn(program, tunnel::cloudflared_run_args(&config.to_string_lossy(), name)?, libc::SIGTERM);
    let (child, rx) = match spawned {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_dir_all(config.parent().unwrap_or(&config));
            return Err(e);
        }
    };
    let found = wait_for(&rx, CLOUDFLARED_TIMEOUT, |line| match tunnel::parse_cloudflared_line(line) {
        CloudflaredLine::Ready => Some(None),
        CloudflaredLine::NeedsLogin => Some(Some(TunnelStatus::NeedsLogin)),
        CloudflaredLine::NotFound => Some(Some(TunnelStatus::NotFound)),
        CloudflaredLine::Other => None,
    });
    // Read at startup: it is not needed once cloudflared answered or gave up.
    let _ = std::fs::remove_dir_all(config.parent().unwrap_or(&config));
    let status = match found {
        Ok(Some(problem)) => problem,
        Ok(None) => match probe_access(host) {
            Ok(AccessCheck::Protected) => TunnelStatus::Ready { kind: "cloudflare".into(), url: tunnel::remote_url(&format!("https://{host}"), token), protected: Some(true) },
            Ok(AccessCheck::Open) if allow_open => {
                TunnelStatus::Ready { kind: "cloudflare".into(), url: tunnel::remote_url(&format!("https://{host}"), token), protected: Some(false) }
            }
            Ok(AccessCheck::Open) => TunnelStatus::Unprotected,
            Ok(AccessCheck::NotRouted) => TunnelStatus::NotRouted,
            Ok(AccessCheck::Unreachable) => TunnelStatus::Unreachable,
            Err(why) => {
                child.stop();
                return Err(why);
            }
        },
        Err(why) => {
            child.stop();
            return Err(format!("cloudflared: {why}"));
        }
    };
    Ok((child, status))
}

/// Starts the tunnel `kind` (`tailscale` | `cloudflare`) in front of the running capy-web, which
/// must listen on loopback. Replaces a running tunnel. Only a `ready` tunnel is kept running; a
/// Cloudflare hostname without Access is `ready` only with `allow_open` (the user's red confirm).
#[tauri::command]
pub async fn web_tunnel_start(
    kind: String,
    tunnel_name: Option<String>,
    hostname: Option<String>,
    allow_open: Option<bool>,
    server: State<'_, WebServer>,
    state: State<'_, WebTunnel>,
) -> Result<TunnelStatus, String> {
    let web = web_serve_status(server.clone()).ok_or("capy-web no está activo")?;
    if web.host != "127.0.0.1" {
        return Err("el túnel necesita capy-web escuchando en 127.0.0.1".into());
    }
    let token = tunnel::token_of(&web.url).ok_or("capy-web no dio su token")?.to_owned();
    let handle = state.inner().clone();
    let port = web.port;
    let started = tauri::async_runtime::spawn_blocking(move || {
        let generation = handle.begin();
        let started = match kind.as_str() {
            "tailscale" => start_tailscale(port, &token),
            "cloudflare" => start_cloudflare(port, &token, tunnel_name.as_deref().unwrap_or_default(), hostname.as_deref().unwrap_or_default(), allow_open == Some(true)),
            other => Err(format!("tipo de túnel desconocido: {other}")),
        };
        started.map(|(child, status)| (generation, child, status))
    })
    .await
    .map_err(|e| e.to_string())??;
    let (generation, child, status) = started;
    if !matches!(status, TunnelStatus::Ready { .. }) {
        child.stop();
        return Ok(status);
    }
    // The capy-web it was started for must still be the one running.
    if web_serve_status(server).is_none_or(|now| now.url != web.url) {
        child.stop();
        return Err("capy-web se detuvo mientras se conectaba el túnel".into());
    }
    state.keep(generation, Running { child, status: status.clone(), web_url: web.url })?;
    Ok(status)
}

#[tauri::command]
pub async fn web_tunnel_stop(state: State<'_, WebTunnel>) -> Result<(), String> {
    let handle = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || handle.stop()).await.map_err(|e| e.to_string())
}

/// The running tunnel, if it is still up and capy-web too (a tunnel to nothing is stopped).
#[tauri::command]
pub fn web_tunnel_status(server: State<WebServer>, state: State<WebTunnel>) -> Option<TunnelStatus> {
    let web_url = web_serve_status(server).map(|w| w.url);
    let mut slot = state.slot();
    if slot.as_ref().is_some_and(|r| r.child.exited.load(Ordering::SeqCst) || web_url.as_deref() != Some(r.web_url.as_str())) {
        if let Some(r) = slot.take() {
            r.child.stop();
        }
    }
    slot.as_ref().map(|r| r.status.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_the_line_that_decides() {
        let (tx, rx) = mpsc::channel();
        for line in ["starting", "https://pc.ts.net/", "later"] {
            tx.send(line.to_string()).unwrap();
        }
        let got = wait_for(&rx, Duration::from_secs(1), |l| l.starts_with("https://").then(|| l.to_owned()));
        assert_eq!(got.unwrap(), "https://pc.ts.net/");
    }

    #[test]
    fn an_exit_reports_the_last_line_and_silence_times_out() {
        let (tx, rx) = mpsc::channel();
        tx.send("error: port in use".to_string()).unwrap();
        drop(tx);
        assert_eq!(wait_for(&rx, Duration::from_secs(1), |_| None::<()>).unwrap_err(), "error: port in use");
        let (_tx, rx) = mpsc::channel::<String>();
        assert!(wait_for(&rx, Duration::from_millis(50), |_| None::<()>).unwrap_err().contains("no respondió"));
    }

    #[test]
    fn a_spawned_tunnel_streams_its_output_and_stops() {
        let (child, rx) = spawn(PathBuf::from("/bin/sh"), vec!["-c".into(), "echo ready; echo oops >&2; sleep 30".into()], libc::SIGTERM).unwrap();
        let mut seen = Vec::new();
        let _ = wait_for(&rx, Duration::from_secs(5), |l| {
            seen.push(l.to_owned());
            (seen.len() == 2).then_some(())
        });
        seen.sort();
        assert_eq!(seen, vec!["oops", "ready"]);
        child.stop();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !child.exited.load(Ordering::SeqCst) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(child.exited.load(Ordering::SeqCst));
    }

    fn sleeper() -> Child {
        spawn(PathBuf::from("/bin/sh"), vec!["-c".into(), "sleep 30".into()], libc::SIGTERM).unwrap().0
    }

    fn running(child: Child, web_url: &str) -> Running {
        Running { child, status: TunnelStatus::NeedsLogin, web_url: web_url.into() }
    }

    #[test]
    fn a_stop_during_a_start_drops_the_tunnel_it_brings_up() {
        let tunnel = WebTunnel::default();
        let generation = tunnel.begin();
        tunnel.stop(); // "Detener" while connecting
        let child = sleeper();
        let exited = child.exited.clone();
        assert!(tunnel.keep(generation, running(child, "u")).is_err());
        assert!(tunnel.slot().is_none());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !exited.load(Ordering::SeqCst) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(exited.load(Ordering::SeqCst), "the late tunnel was stopped");
    }

    #[test]
    fn keeping_a_tunnel_stops_the_one_it_replaces_and_its_capy_web_exit_stops_it() {
        let tunnel = WebTunnel::default();
        let first = sleeper();
        let first_exited = first.exited.clone();
        tunnel.keep(tunnel.0.generation.load(Ordering::SeqCst), running(first, "u1")).unwrap();
        tunnel.keep(tunnel.0.generation.load(Ordering::SeqCst), running(sleeper(), "u2")).unwrap();
        tunnel.stop_for("u1");
        assert!(tunnel.slot().is_some(), "another capy-web's exit leaves it alone");
        tunnel.stop_for("u2");
        assert!(tunnel.slot().is_none());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !first_exited.load(Ordering::SeqCst) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(first_exited.load(Ordering::SeqCst));
    }

    #[test]
    fn statuses_serialize_for_the_dialog() {
        let ready = TunnelStatus::Ready { kind: "cloudflare".into(), url: "https://capy.example.com/#token=x".into(), protected: Some(true) };
        assert_eq!(serde_json::to_value(&ready).unwrap(), serde_json::json!({ "state": "ready", "kind": "cloudflare", "url": "https://capy.example.com/#token=x", "protected": true }));
        assert_eq!(serde_json::to_value(TunnelStatus::NeedsOperator).unwrap(), serde_json::json!({ "state": "needsOperator" }));
        assert_eq!(serde_json::to_value(TunnelStatus::Unprotected).unwrap(), serde_json::json!({ "state": "unprotected" }));
        assert_eq!(serde_json::to_value(TunnelStatus::NeedsEnable { url: "u".into() }).unwrap(), serde_json::json!({ "state": "needsEnable", "url": "u" }));
    }
}
