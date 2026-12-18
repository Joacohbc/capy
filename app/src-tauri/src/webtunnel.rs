//! Remote access to the capy-web this desktop started (D47): `tailscale serve` (HTTPS inside the
//! tailnet) or the user's named Cloudflare Tunnel, checked to be behind Cloudflare Access. Each
//! tunnel is a child that dies with this window and is stopped with capy-web. The parsing and the
//! argv live in `capy_core::tunnel`.

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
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
}

struct Running {
    child: Child,
    status: TunnelStatus,
}

#[derive(Default)]
pub struct WebTunnel(Mutex<Option<Running>>);

impl WebTunnel {
    fn slot(&self) -> std::sync::MutexGuard<'_, Option<Running>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn stop(&self) {
        if let Some(running) = self.slot().take() {
            running.child.stop();
        }
    }
}

impl Drop for WebTunnel {
    fn drop(&mut self) {
        self.stop();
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
            for r in readers {
                let _ = r.join();
            }
            let _ = child.wait();
            done.store(true, Ordering::SeqCst);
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

fn detect_tailscale() -> Option<tunnel::TailscaleInfo> {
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

fn probe_access(host: &str) -> Result<AccessCheck, String> {
    let mut argv = vec!["curl".to_string()];
    argv.extend(tunnel::access_probe_args(host)?);
    let mut last = AccessCheck::Unreachable;
    for attempt in 0..PROBE_TRIES {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(2));
        }
        let out = run(&argv, None, Duration::from_secs(15))?;
        last = tunnel::classify_access(&out.stdout);
        if matches!(last, AccessCheck::Protected | AccessCheck::Open) {
            break;
        }
    }
    Ok(last)
}

fn start_cloudflare(port: u16, token: &str, name: &str, host: &str) -> Result<(Child, TunnelStatus), String> {
    tunnel::validate_tunnel_name(name)?;
    tunnel::validate_hostname(host)?;
    let program = resolve_program("cloudflared").ok_or("cloudflared no está instalado")?;
    let (child, rx) = spawn(program, tunnel::cloudflared_run_args(port, name)?, libc::SIGTERM)?;
    let found = wait_for(&rx, CLOUDFLARED_TIMEOUT, |line| match tunnel::parse_cloudflared_line(line) {
        CloudflaredLine::Ready => Some(None),
        CloudflaredLine::NeedsLogin => Some(Some(TunnelStatus::NeedsLogin)),
        CloudflaredLine::NotFound => Some(Some(TunnelStatus::NotFound)),
        CloudflaredLine::Other => None,
    });
    let status = match found {
        Ok(Some(problem)) => problem,
        Ok(None) => match probe_access(host) {
            Ok(AccessCheck::Protected) => TunnelStatus::Ready { kind: "cloudflare".into(), url: tunnel::remote_url(&format!("https://{host}"), token), protected: Some(true) },
            Ok(AccessCheck::Open) => TunnelStatus::Ready { kind: "cloudflare".into(), url: tunnel::remote_url(&format!("https://{host}"), token), protected: Some(false) },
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
/// must listen on loopback. Replaces a running tunnel. Only a `ready` tunnel is kept running.
#[tauri::command]
pub async fn web_tunnel_start(
    kind: String,
    tunnel_name: Option<String>,
    hostname: Option<String>,
    server: State<'_, WebServer>,
    state: State<'_, WebTunnel>,
) -> Result<TunnelStatus, String> {
    let web = web_serve_status(server).ok_or("capy-web no está activo")?;
    if web.host != "127.0.0.1" {
        return Err("el túnel necesita capy-web escuchando en 127.0.0.1".into());
    }
    let token = tunnel::token_of(&web.url).ok_or("capy-web no dio su token")?.to_owned();
    state.stop();
    let started = tauri::async_runtime::spawn_blocking(move || match kind.as_str() {
        "tailscale" => start_tailscale(web.port, &token),
        "cloudflare" => start_cloudflare(web.port, &token, tunnel_name.as_deref().unwrap_or_default(), hostname.as_deref().unwrap_or_default()),
        other => Err(format!("tipo de túnel desconocido: {other}")),
    })
    .await
    .map_err(|e| e.to_string())??;
    let (child, status) = started;
    if matches!(status, TunnelStatus::Ready { .. }) {
        *state.slot() = Some(Running { child, status: status.clone() });
    } else {
        child.stop();
    }
    Ok(status)
}

#[tauri::command]
pub fn web_tunnel_stop(state: State<WebTunnel>) {
    state.stop();
}

/// The running tunnel, if it is still up and capy-web too (a tunnel to nothing is stopped).
#[tauri::command]
pub fn web_tunnel_status(server: State<WebServer>, state: State<WebTunnel>) -> Option<TunnelStatus> {
    let web_up = web_serve_status(server).is_some();
    let mut slot = state.slot();
    if slot.as_ref().is_some_and(|r| r.child.exited.load(Ordering::SeqCst) || !web_up) {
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

    #[test]
    fn statuses_serialize_for_the_dialog() {
        let ready = TunnelStatus::Ready { kind: "cloudflare".into(), url: "https://capy.example.com/#token=x".into(), protected: Some(true) };
        assert_eq!(serde_json::to_value(&ready).unwrap(), serde_json::json!({ "state": "ready", "kind": "cloudflare", "url": "https://capy.example.com/#token=x", "protected": true }));
        assert_eq!(serde_json::to_value(TunnelStatus::NeedsOperator).unwrap(), serde_json::json!({ "state": "needsOperator" }));
        assert_eq!(serde_json::to_value(TunnelStatus::NeedsEnable { url: "u".into() }).unwrap(), serde_json::json!({ "state": "needsEnable", "url": "u" }));
    }
}
