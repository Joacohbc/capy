//! Remote access to the capy-web this desktop started (D47): `tailscale serve` (HTTPS inside the
//! tailnet), the user's named Cloudflare Tunnel checked to be behind Cloudflare Access, or,
//! without a Cloudflare login, a quick tunnel open only to the emails the user lists. Each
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
use capy_core::tunnel::{self, AccessCheck, CloudflaredLine, QuickLine, ServeLine};
use serde::Serialize;
use tauri::State;

use crate::webserve::{with_current_token, WebServer};

const SERVE_TIMEOUT: Duration = Duration::from_secs(20);
const CLOUDFLARED_TIMEOUT: Duration = Duration::from_secs(30);
const DETECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Tries of the Access probe while the hostname is not reachable yet, two seconds apart.
const PROBE_TRIES: u32 = 4;
/// The same for a quick tunnel, whose brand-new hostname takes longer to resolve.
const QUICK_PROBE_TRIES: u32 = 10;
/// Longest output line kept from a tunnel; the rest of the line is dropped.
const MAX_LINE: usize = 4096;
/// Output lines kept to explain a failure.
const TAIL_LINES: usize = 8;
/// How long stopping a tunnel waits for it to exit, so the next one can take the same port.
const STOP_WAIT: Duration = Duration::from_secs(3);
/// Config folders of a cloudflared start older than this are leftovers of a capy that died.
const STALE_CONFIG: Duration = Duration::from_secs(600);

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
    /// Cloudflare quick tunnel: this `cloudflared` has no `--allowed-mail`.
    NeedsUpdate,
}

impl TunnelStatus {
    fn with_current_token(mut self, server: &WebServer) -> Self {
        if let Self::Ready { url, .. } = &mut self {
            *url = with_current_token(server, std::mem::take(url));
        }
        self
    }
}

/// A tunnel child: stopped with `signal` (SIGKILL if it does not exit within STOP_WAIT, then
/// `cleanup` runs), and with this process (`PR_SET_PDEATHSIG`).
pub(crate) struct Child {
    pid: i32,
    exited: Arc<AtomicBool>,
    signal: i32,
    stopping: Arc<AtomicBool>,
    /// Undoes what the tunnel leaves behind when it had to be killed (`tailscale serve … off`).
    cleanup: Option<Vec<String>>,
}

impl Child {
    pub(crate) fn has_exited(&self) -> bool {
        self.exited.load(Ordering::SeqCst)
    }

    /// Asks it to stop; a tunnel that ignores it is killed, so it never keeps forwarding a port
    /// the next capy-web may take.
    pub(crate) fn stop(&self) {
        if self.exited.load(Ordering::SeqCst) || self.stopping.swap(true, Ordering::SeqCst) {
            return;
        }
        // SAFETY: plain kill(2) on the child we spawned and still wait on.
        unsafe { libc::kill(self.pid, self.signal) };
        let (pid, exited, cleanup) = (self.pid, self.exited.clone(), self.cleanup.clone());
        std::thread::spawn(move || {
            let deadline = Instant::now() + STOP_WAIT;
            while !exited.load(Ordering::SeqCst) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(50));
            }
            if !exited.load(Ordering::SeqCst) {
                // SAFETY: as above; it has not been reaped, so the pid is still ours.
                unsafe { libc::kill(pid, libc::SIGKILL) };
                if let Some(argv) = cleanup {
                    let _ = run(&argv, None, DETECT_TIMEOUT);
                }
            }
        });
    }

    /// Stops it and waits up to `wait` for it to exit.
    pub(crate) fn stop_and_wait(&self, wait: Duration) {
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
pub(crate) fn spawn(program: PathBuf, args: Vec<String>, signal: i32, cleanup: Option<Vec<String>>) -> Result<(Child, mpsc::Receiver<String>), String> {
    let name = program.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut cmd = Command::new(&program);
    cmd.args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.current_dir(std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_dir()).unwrap_or_else(|| PathBuf::from("/")));
    capy_core::env::scrub_agent_markers(&mut cmd);
    // cloudflared reads flags from TUNNEL_* (TUNNEL_TOKEN would run another tunnel with its
    // dashboard ingress instead of capy's): only the argv decides what is served. The same
    // scrub runs for every `cloudflared` started through capy_core::exec (create, route dns).
    capy_core::env::scrub_tool_flags(&program, &mut cmd);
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
    Ok((Child { pid, exited, signal, stopping: Arc::default(), cleanup }, lines_rx))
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
    let argv = |args: &[&str]| args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let quick_protect = run(&argv(&["cloudflared", "--version"]), None, DETECT_TIMEOUT).is_ok_and(|out| tunnel::supports_allowed_mail(&out.stdout));
    Some(match run(&argv(&["cloudflared", "tunnel", "list", "-o", "json"]), None, DETECT_TIMEOUT) {
        Ok(out) if out.code == Some(0) => tunnel::CloudflaredInfo { logged_in: true, tunnels: tunnel::parse_tunnel_list(&out.stdout), zones: login_zones(), quick_protect },
        _ => tunnel::CloudflaredInfo { quick_protect, ..Default::default() },
    })
}

/// `cert.pem` of `cloudflared tunnel login`, where cloudflared looks for it.
fn cert_pem() -> Option<tunnel::CertToken> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let dirs = [home.join(".cloudflared"), home.join(".cloudflare-warp"), home.join("cloudflare-warp"), PathBuf::from("/etc/cloudflared"), PathBuf::from("/usr/local/etc/cloudflared")];
    dirs.iter().find_map(|d| std::fs::read_to_string(d.join("cert.pem")).ok()).and_then(|pem| tunnel::parse_cert_pem(&pem))
}

/// GET to the Cloudflare API with the login's token, handed to curl through stdin.
fn cloudflare_api(token: &tunnel::CertToken, path: &str) -> Result<String, String> {
    use std::io::Write;
    let program = resolve_program("curl").ok_or("no se encontró curl")?;
    let mut cmd = capy_core::exec::command(&program, &tunnel::cloudflare_api_args(path)?);
    cmd.stdin(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("curl: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "Authorization: Bearer {}", token.api_token);
    }
    // curl ends within --max-time; its answer is small.
    let out = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The zones the login can route hostnames in: all the token lists, else the login's own.
fn login_zones() -> Vec<String> {
    let Some(token) = cert_pem() else { return Vec::new() };
    let listed = cloudflare_api(&token, &format!("/zones?per_page={}", tunnel::MAX_ZONES)).map(|j| tunnel::parse_zones(&j)).unwrap_or_default();
    if !listed.is_empty() {
        return listed;
    }
    cloudflare_api(&token, &format!("/zones/{}", token.zone_id)).map(|j| tunnel::parse_zones(&j)).unwrap_or_default()
}

/// Creates the named tunnel if the account does not have it and points `hostname` at it. The
/// hostname must be under one of the login's zones; an existing DNS record is never replaced.
#[tauri::command]
pub async fn web_cloudflare_setup(tunnel_name: String, hostname: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        tunnel::validate_tunnel_name(&tunnel_name)?;
        tunnel::validate_hostname(&hostname)?;
        let info = detect_cloudflared().ok_or("cloudflared no está instalado")?;
        if !info.logged_in {
            return Err("cloudflared no tiene sesión iniciada (cloudflared tunnel login)".into());
        }
        if tunnel::zone_of(&hostname, &info.zones).is_none() {
            return Err(format!("{hostname} no es un subdominio de tus zonas de Cloudflare ({})", info.zones.join(", ")));
        }
        let cloudflared = |args: Vec<String>| {
            let argv: Vec<String> = std::iter::once("cloudflared".to_string()).chain(args).collect();
            run(&argv, None, Duration::from_secs(60))
        };
        if !info.tunnels.contains(&tunnel_name) {
            let out = cloudflared(tunnel::cloudflared_create_args(&tunnel_name)?)?;
            if out.code != Some(0) {
                let why = out.stderr.lines().chain(out.stdout.lines()).map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("sin salida").to_owned();
                return Err(format!("no se pudo crear el túnel {tunnel_name}: {why}"));
            }
        }
        let out = cloudflared(tunnel::cloudflared_route_args(&tunnel_name, &hostname)?)?;
        tunnel::check_route_output(&format!("{}\n{}", out.stdout, out.stderr), &hostname)
    })
    .await
    .map_err(|e| e.to_string())?
}

const KEYRING_KEY: &str = "cloudflare";

/// The Cloudflare config kept in the system keyring (empty when there is none).
#[tauri::command]
pub async fn web_cloudflare_config_get() -> Result<tunnel::CloudflareConfig, String> {
    tauri::async_runtime::spawn_blocking(|| Ok(crate::secrets::get(KEYRING_KEY)?.map(|j| tunnel::CloudflareConfig::from_json(&j)).unwrap_or_default()))
        .await
        .map_err(|e| e.to_string())?
}

/// Saves the Cloudflare config, encrypted at rest by the system keyring.
#[tauri::command]
pub async fn web_cloudflare_config_set(config: tunnel::CloudflareConfig) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let json = serde_json::to_string(&config.validated()).map_err(|e| e.to_string())?;
        crate::secrets::set(KEYRING_KEY, "capy: Cloudflare Tunnel", &json)
    })
    .await
    .map_err(|e| e.to_string())?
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

/// The URL a tunnel gives out: capy-web's with its token, a dev port's as is.
fn exposed_url(base: &str, token: Option<&str>) -> String {
    match token {
        Some(token) => tunnel::remote_url(base, token),
        None => base.trim().trim_end_matches('/').to_owned(),
    }
}

/// `tailscale serve` for `port`: capy-web's (with `token`) or a dev port's.
pub(crate) fn start_tailscale(port: u16, token: Option<&str>, v6: bool) -> Result<(Child, TunnelStatus), String> {
    let info = detect_tailscale().ok_or("Tailscale no está instalado")?;
    let dns_name = info.dns_name.filter(|_| info.running).ok_or("Tailscale no está conectado (tailscale up)")?;
    let program = resolve_program("tailscale").ok_or("Tailscale no está instalado")?;
    // SIGINT, like Ctrl+C: tailscale serve removes its foreground config on the way out.
    let off = std::iter::once("tailscale".to_string()).chain(tunnel::tailscale_serve_off_args(port)).collect();
    let (child, rx) = spawn(program, tunnel::tailscale_serve_args(port, v6), libc::SIGINT, Some(off))?;
    let found = wait_for(&rx, SERVE_TIMEOUT, |line| match tunnel::parse_serve_line(line, &dns_name) {
        ServeLine::Ready(url) => Some(TunnelStatus::Ready { kind: "tailscale".into(), url: exposed_url(&url, token), protected: None }),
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

/// How a tunnel's hostname is checked: the login that proves it is protected, and how long a
/// new hostname may take to answer.
#[derive(Clone, Copy)]
pub(crate) enum Probe {
    /// Cloudflare Access in front of a named tunnel.
    Access,
    /// cloudflared's own one-time PIN login in front of a quick tunnel.
    Quick,
}

/// Asks `host` for `path` until it answers through Cloudflare (the login or capy-web).
fn probe_path(host: &str, path: &str, probe: Probe) -> Result<AccessCheck, String> {
    let mut argv = vec!["curl".to_string()];
    argv.extend(tunnel::access_probe_args(host, path)?);
    let mut last = AccessCheck::Unreachable;
    let tries = match probe {
        Probe::Access => PROBE_TRIES,
        Probe::Quick => QUICK_PROBE_TRIES,
    };
    for attempt in 0..tries {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(2));
        }
        let out = run(&argv, None, Duration::from_secs(15))?;
        last = match probe {
            Probe::Access => tunnel::classify_access(&out.stdout, host),
            Probe::Quick => tunnel::classify_quick_access(&out.stdout, host),
        };
        if matches!(last, AccessCheck::Protected | AccessCheck::Open) {
            break;
        }
    }
    Ok(last)
}

/// The same for a dev port: only `/`, and anything the server answers counts as open.
pub(crate) fn probe_dev(host: &str, probe: Probe) -> Result<AccessCheck, String> {
    let mut argv = vec!["curl".to_string()];
    argv.extend(tunnel::access_probe_args(host, "/")?);
    let tries = match probe {
        Probe::Access => PROBE_TRIES,
        Probe::Quick => QUICK_PROBE_TRIES,
    };
    let mut last = AccessCheck::Unreachable;
    for attempt in 0..tries {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(2));
        }
        let out = run(&argv, None, Duration::from_secs(15))?;
        last = tunnel::classify_dev(&out.stdout, host, matches!(probe, Probe::Quick));
        if matches!(last, AccessCheck::Protected | AccessCheck::Open) {
            break;
        }
    }
    Ok(last)
}

/// Protected only if every capy-web path is behind the login; open if any one is reachable.
fn probe_access(host: &str, probe: Probe) -> Result<AccessCheck, String> {
    let mut result = AccessCheck::Protected;
    for path in tunnel::ACCESS_PROBE_PATHS {
        match probe_path(host, path, probe)? {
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

/// Removes `capy-cloudflared-*` folders of this user left by a capy that died while a tunnel was
/// starting. Only old ones: another capy may be starting one right now.
pub fn sweep_stale_configs() {
    use std::os::unix::fs::MetadataExt;
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return };
    // SAFETY: getuid(2) cannot fail.
    let uid = unsafe { libc::getuid() };
    for entry in entries.flatten() {
        let stale = entry.file_name().to_string_lossy().starts_with("capy-cloudflared-")
            && entry.metadata().is_ok_and(|m| m.is_dir() && m.uid() == uid && m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > STALE_CONFIG));
        if stale {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// A private folder (0700) with the config file for `cloudflared`; removed once it has read it.
pub(crate) fn write_config(contents: &str) -> Result<PathBuf, String> {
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
        .and_then(|mut f| f.write_all(contents.as_bytes()));
    if let Err(e) = written {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(format!("no se pudo preparar cloudflared: {e}"));
    }
    Ok(path)
}

/// Runs the named tunnel `name` serving `routes`, up to its first edge connection. `Some` is
/// why it cannot run (no login, no such tunnel); the child is then still returned, to stop.
pub(crate) fn run_named(name: &str, routes: &[(String, u16, bool)]) -> Result<(Child, Option<TunnelStatus>), String> {
    tunnel::validate_tunnel_name(name)?;
    let program = resolve_program("cloudflared").ok_or("cloudflared no está instalado")?;
    let config = write_config(&tunnel::cloudflared_ingress(routes)?)?;
    let spawned = tunnel::cloudflared_run_args(&config.to_string_lossy(), name).and_then(|args| spawn(program, args, libc::SIGTERM, None));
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
    match found {
        Ok(problem) => Ok((child, problem)),
        Err(why) => {
            child.stop();
            Err(format!("cloudflared: {why}"))
        }
    }
}

fn start_cloudflare(port: u16, token: &str, name: &str, host: &str, allow_open: bool) -> Result<(Child, TunnelStatus), String> {
    tunnel::validate_hostname(host)?;
    let (child, problem) = run_named(name, &[(host.to_owned(), port, false)])?;
    let status = match problem {
        Some(problem) => problem,
        None => match probe_access(host, Probe::Access) {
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
    };
    Ok((child, status))
}

/// A quick tunnel restricted to `allowed_mail` or, with none, public: then only with `allow_open`
/// (the user's red confirm), and kept only if what it forwards answers with nothing in front:
/// capy-web (with `token`, known by its marker) or a dev port (`None`, anything it answers).
pub(crate) fn start_cloudflare_quick(port: u16, token: Option<&str>, allowed_mail: Option<&str>, allow_open: bool, v6: bool) -> Result<(Child, TunnelStatus), String> {
    let mails = match allowed_mail.map(str::trim).filter(|m| !m.is_empty()) {
        Some(list) => Some(tunnel::parse_allowed_mail(list)?),
        None if allow_open => None,
        None => return Err("escribe al menos un correo, o confirma el túnel público".into()),
    };
    let want_protected = mails.is_some();
    let program = resolve_program("cloudflared").ok_or("cloudflared no está instalado")?;
    // Empty: the user's ~/.cloudflared/config.yml must not add ingress rules or a tunnel name.
    let config = write_config("{}\n")?;
    let spawned = tunnel::cloudflared_quick_args(&config.to_string_lossy(), port, v6, mails.as_deref()).and_then(|args| spawn(program, args, libc::SIGTERM, None));
    let (child, rx) = match spawned {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_dir_all(config.parent().unwrap_or(&config));
            return Err(e);
        }
    };
    let (mut host, mut protected) = (None, false);
    let found = wait_for(&rx, CLOUDFLARED_TIMEOUT, |line| match tunnel::parse_quick_line(line) {
        QuickLine::Host(h) => {
            host.get_or_insert(h);
            None
        }
        QuickLine::Protected => {
            protected = true;
            None
        }
        QuickLine::Public if want_protected => Some(Err("cloudflared anunció un túnel público: se detuvo".to_string())),
        QuickLine::Public => None,
        QuickLine::Unsupported => Some(Ok(Some(TunnelStatus::NeedsUpdate))),
        QuickLine::Ready => Some(Ok(None)),
        QuickLine::Other => None,
    });
    let _ = std::fs::remove_dir_all(config.parent().unwrap_or(&config));
    let status = match found {
        Ok(Ok(Some(problem))) => problem,
        Ok(Ok(None)) => {
            let host = match host {
                Some(host) if protected || !want_protected => host,
                Some(_) => {
                    child.stop();
                    return Err("cloudflared no confirmó la protección por correo: se detuvo".into());
                }
                None => {
                    child.stop();
                    return Err("cloudflared no dio la URL del túnel rápido".into());
                }
            };
            let url = exposed_url(&format!("https://{host}"), token);
            let checked = if token.is_some() { probe_access(&host, Probe::Quick) } else { probe_dev(&host, Probe::Quick) };
            match checked {
                Ok(AccessCheck::Protected) => TunnelStatus::Ready { kind: "cloudflare-quick".into(), url, protected: Some(true) },
                // Never kept with a list: the emails are the whole point of that tunnel.
                Ok(AccessCheck::Open) if want_protected => TunnelStatus::Unprotected,
                Ok(AccessCheck::Open) => TunnelStatus::Ready { kind: "cloudflare-quick".into(), url, protected: Some(false) },
                Ok(_) => TunnelStatus::Unreachable,
                Err(why) => {
                    child.stop();
                    return Err(why);
                }
            }
        }
        Ok(Err(why)) | Err(why) => {
            child.stop();
            return Err(format!("cloudflared: {why}"));
        }
    };
    Ok((child, status))
}

/// Starts the tunnel `kind` (`tailscale` | `cloudflare` | `cloudflare-quick`) in front of the running capy-web, which
/// must listen on loopback. Replaces a running tunnel. Only a `ready` tunnel is kept running; a
/// Cloudflare hostname without Access is `ready` only with `allow_open` (the user's red confirm).
#[tauri::command]
pub async fn web_tunnel_start(
    kind: String,
    tunnel_name: Option<String>,
    hostname: Option<String>,
    allow_open: Option<bool>,
    allowed_mail: Option<String>,
    server: State<'_, WebServer>,
    state: State<'_, WebTunnel>,
) -> Result<TunnelStatus, String> {
    let web = crate::webserve::running(&server).ok_or("capy-web no está activo")?;
    if web.host != "127.0.0.1" {
        return Err("el túnel necesita capy-web escuchando en 127.0.0.1".into());
    }
    let token = tunnel::token_of(&web.url).ok_or("capy-web no dio su token")?.to_owned();
    let handle = state.inner().clone();
    let port = web.port;
    let started = tauri::async_runtime::spawn_blocking(move || {
        let generation = handle.begin();
        let started = match kind.as_str() {
            "tailscale" => start_tailscale(port, Some(&token), false),
            "cloudflare" => start_cloudflare(port, &token, tunnel_name.as_deref().unwrap_or_default(), hostname.as_deref().unwrap_or_default(), allow_open == Some(true)),
            "cloudflare-quick" => start_cloudflare_quick(port, Some(&token), allowed_mail.as_deref(), allow_open == Some(true), false),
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
    if crate::webserve::running(&server).is_none_or(|now| now.url != web.url) {
        child.stop();
        return Err("capy-web se detuvo mientras se conectaba el túnel".into());
    }
    let TunnelStatus::Ready { url, .. } = &status else { return Ok(status) };
    let url = url.clone();
    state.keep(generation, Running { child, status: status.clone(), web_url: web.url.clone() })?;
    // From now on capy-web serves this tunnel's origin only, and drops the loopback page.
    if let Err(why) = crate::webserve::pin_origin(&server, &web.url, &url) {
        state.stop_for(&web.url);
        return Err(why);
    }
    Ok(status.with_current_token(&server))
}

#[tauri::command]
pub async fn web_tunnel_stop(state: State<'_, WebTunnel>) -> Result<(), String> {
    let handle = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || handle.stop()).await.map_err(|e| e.to_string())
}

/// The running tunnel, if it is still up and capy-web too (a tunnel to nothing is stopped).
#[tauri::command]
pub fn web_tunnel_status(server: State<WebServer>, state: State<WebTunnel>) -> Option<TunnelStatus> {
    let web_url = crate::webserve::running(&server).map(|w| w.url);
    let mut slot = state.slot();
    if slot.as_ref().is_some_and(|r| r.child.exited.load(Ordering::SeqCst) || web_url.as_deref() != Some(r.web_url.as_str())) {
        if let Some(r) = slot.take() {
            r.child.stop();
        }
    }
    let status = slot.as_ref().map(|r| r.status.clone());
    drop(slot);
    status.map(|status| status.with_current_token(&server))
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
        let (child, rx) = spawn(PathBuf::from("/bin/sh"), vec!["-c".into(), "echo ready; echo oops >&2; sleep 30".into()], libc::SIGTERM, None).unwrap();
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
    fn a_tunnel_that_ignores_its_signal_is_killed_and_cleaned_up() {
        let dir = std::env::temp_dir().join(format!("capy-kill-test-{}", std::process::id()));
        let marker = dir.join("cleaned");
        std::fs::create_dir_all(&dir).unwrap();
        let cleanup = vec!["/bin/sh".into(), "-c".into(), format!("touch {}", marker.display())];
        let (child, _rx) = spawn(PathBuf::from("/bin/sh"), vec!["-c".into(), "trap '' TERM; while :; do sleep 1; done".into()], libc::SIGTERM, Some(cleanup)).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        child.stop_and_wait(STOP_WAIT + Duration::from_secs(3));
        assert!(child.exited.load(Ordering::SeqCst), "killed after STOP_WAIT");
        let deadline = Instant::now() + Duration::from_secs(5);
        while !marker.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(marker.exists(), "what it left behind is undone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn sleeper() -> Child {
        spawn(PathBuf::from("/bin/sh"), vec!["-c".into(), "sleep 30".into()], libc::SIGTERM, None).unwrap().0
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
        assert_eq!(serde_json::to_value(TunnelStatus::NeedsUpdate).unwrap(), serde_json::json!({ "state": "needsUpdate" }));
        assert_eq!(serde_json::to_value(TunnelStatus::NeedsEnable { url: "u".into() }).unwrap(), serde_json::json!({ "state": "needsEnable", "url": "u" }));
    }
}
