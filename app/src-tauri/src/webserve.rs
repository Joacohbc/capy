//! Starts `capy-web` on demand from the desktop, so this machine's terminals, agents and Spaces can
//! be opened from a browser (D43). Off until the user asks; it dies with this window.

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::State;

const DEFAULT_PORT: u16 = 7474;
const READY_TIMEOUT: Duration = Duration::from_secs(8);
/// Ports tried from the default one up when it is taken.
const PORT_TRIES: u16 = 10;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct WebServe {
    /// What to open in the browser, token included (`http://127.0.0.1:<port>/#token=…`).
    pub url: String,
    pub port: u16,
    /// Address it listens on: `127.0.0.1`, or this machine's Tailscale IP (D47).
    pub host: String,
    /// The one origin capy-web serves: its own address until a tunnel pins the tunnel's.
    pub origin: String,
}

type Renewed = Arc<Mutex<Option<String>>>;

/// The running capy-web: its pid and whether it has exited (set by the thread that waits on it).
struct Running {
    pid: i32,
    exited: Arc<AtomicBool>,
    /// Its `url` tells this run from others: it keeps the first token.
    info: WebServe,
    /// The token it made when the user revoked all.
    renewed: Renewed,
    /// capy-web's stdin: "Abrir" hands it one-time codes (`otk <code>`) so the token never
    /// lands on a command line other local users can read.
    stdin: Option<std::process::ChildStdin>,
}

impl Running {
    fn stop(&self) {
        if !self.exited.load(Ordering::SeqCst) {
            // SAFETY: plain kill(2) on the child we spawned and still wait on.
            unsafe { libc::kill(self.pid, libc::SIGTERM) };
        }
    }
}

#[derive(Default)]
pub struct WebServer(Mutex<Option<Running>>);

impl Drop for WebServer {
    fn drop(&mut self) {
        if let Some(running) = self.0.get_mut().ok().and_then(Option::take) {
            running.stop();
        }
    }
}

/// The URL `capy-web` prints once it listens (the indented `http://…/#token=…` line).
pub fn ready_url(line: &str) -> Option<String> {
    let line = line.trim();
    (line.starts_with("http://") && line.contains("/#token=")).then(|| line.to_owned())
}

/// `capy-web` next to this binary (installed or `target/release`), else the one on `PATH`.
fn binary(exe: &Path) -> PathBuf {
    exe.parent().map(|d| d.join("capy-web")).filter(|p| p.is_file()).unwrap_or_else(|| PathBuf::from("capy-web"))
}

/// The UI bundle `capy-web` serves when it would not find it itself: in a development build
/// (`target/release/capy`) it is the repository's `app/dist`.
pub fn dev_dist(exe: &Path) -> Option<PathBuf> {
    if option_env!("CAPY_RELEASE").is_some() {
        return None;
    }
    let repo = exe.parent()?.parent()?.parent()?;
    let dist = repo.join("app/dist");
    dist.join("index.html").is_file().then_some(dist)
}

fn lock(server: &WebServer) -> std::sync::MutexGuard<'_, Option<Running>> {
    server.0.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the user opens: `url` with the token that is good now.
#[tauri::command]
pub fn web_serve_status(server: State<WebServer>) -> Option<WebServe> {
    let mut info = running(&server)?;
    info.url = with_current_token(&server, info.url);
    Some(info)
}

/// `url` with the token that capy-web has now, if it had to make another.
pub fn with_current_token(server: &WebServer, url: String) -> String {
    let renewed = lock(server).as_ref().and_then(|running| running.renewed.lock().unwrap_or_else(|e| e.into_inner()).clone());
    replace_token(url, renewed.as_deref())
}

fn replace_token(url: String, token: Option<&str>) -> String {
    match token.zip(url.split_once("#token=")) {
        Some((token, (base, _))) => format!("{base}#token={token}"),
        None => url,
    }
}

pub fn running(server: &WebServer) -> Option<WebServe> {
    let mut slot = lock(server);
    if slot.as_ref().is_some_and(|r| r.exited.load(Ordering::SeqCst)) {
        *slot = None;
    }
    slot.as_ref().map(|r| r.info.clone())
}

/// Where capy-web may listen when the desktop starts it: loopback, or this machine's Tailscale
/// IPv4 (plain HTTP, but WireGuard-encrypted and reachable only from the tailnet).
pub fn bind_host(bind: Option<&str>) -> Result<String, String> {
    match bind.map(str::trim).filter(|b| !b.is_empty()) {
        None | Some("127.0.0.1") => Ok("127.0.0.1".into()),
        Some(ip) if capy_core::tunnel::is_tailscale_ipv4(ip) => Ok(ip.to_owned()),
        Some(other) => Err(format!("capy-web solo escucha en 127.0.0.1 o en la IP de Tailscale, no en «{other}»")),
    }
}

/// Starts `capy-web` on `port` (default 7474), on 127.0.0.1 or, with `tailscale_ip`, on this
/// machine's Tailscale IPv4 as `tailscale status` reports it (never an address from the UI); or
/// returns the running one. Running on another address, it is restarted there (and its tunnel
/// stopped). `fresh` restarts it anyway, for a new token.
#[tauri::command]
pub async fn web_serve_start(
    port: Option<u16>,
    tailscale_ip: Option<bool>,
    fresh: Option<bool>,
    server: State<'_, WebServer>,
    tunnel: State<'_, crate::webtunnel::WebTunnel>,
) -> Result<WebServe, String> {
    let bind = if tailscale_ip == Some(true) {
        let info = tauri::async_runtime::spawn_blocking(crate::webtunnel::detect_tailscale).await.map_err(|e| e.to_string())?;
        Some(info.filter(|i| i.running).and_then(|i| i.ipv4).ok_or("Tailscale no está conectado o no tiene una IPv4")?)
    } else {
        None
    };
    let host = bind_host(bind.as_deref())?;
    if let Some(info) = web_serve_status(server.clone()) {
        if info.host == host && fresh != Some(true) {
            return Ok(info);
        }
        web_serve_stop(server.clone(), tunnel.clone()).await?;
    }
    let first = port.unwrap_or(DEFAULT_PORT);
    let its_tunnel = tunnel.inner().clone();
    let running = tauri::async_runtime::spawn_blocking(move || {
        // The default port may be taken (another capy's capy-web): the next free one will do.
        let tries = if port.is_some() { 1 } else { PORT_TRIES };
        let mut last = String::new();
        for port in (first..=u16::MAX).take(tries as usize) {
            match launch(&host, port, its_tunnel.clone()) {
                Ok(running) => return Ok(running),
                Err(why) if port_in_use(&why) => last = why,
                Err(why) => return Err(why),
            }
        }
        Err(last)
    })
    .await
    .map_err(|e| e.to_string())??;
    let info = running.info.clone();
    *lock(&server) = Some(running);
    Ok(info)
}

/// capy-web failed because its port is taken (EADDRINUSE).
pub fn port_in_use(why: &str) -> bool {
    why.contains("(os error 98)")
}

/// Spawns capy-web on `host:port` and waits for its URL. Blocking.
fn launch(host: &str, port: u16, its_tunnel: crate::webtunnel::WebTunnel) -> Result<Running, String> {
    let host = host.to_owned();
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(binary(&exe));
    let origin = format!("http://{host}:{port}");
    cmd.arg("--bind").arg(&host).arg("--port").arg(port.to_string()).arg("--origin").arg(&origin).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Never the folder capy was started from: nothing there may stand in for the UI.
    cmd.current_dir(std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_dir()).unwrap_or_else(|| PathBuf::from("/")));
    if let Some(dist) = dev_dist(&exe) {
        cmd.env("CAPY_WEB_DIST", dist);
    }
    cmd.env_remove("CAPY_WEB_TOKEN");
    capy_core::env::scrub_agent_markers(&mut cmd);
    // SAFETY: prctl is async-signal-safe; it only asks the kernel to stop capy-web with us.
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    // Spawned and waited on by a thread of its own: PR_SET_PDEATHSIG fires when the thread that
    // spawned the child ends, so it must live exactly as long as capy-web.
    let exited = Arc::new(AtomicBool::new(false));
    let (spawned_tx, spawned_rx) = mpsc::channel();
    let (url_tx, url_rx) = mpsc::channel();
    let done = exited.clone();
    let renewed = Renewed::default();
    let renewed_later = renewed.clone();
    std::thread::Builder::new().name("capy-web".into()).spawn(move || {
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(e) => {
                done.store(true, Ordering::SeqCst);
                let _ = spawned_tx.send(Err(format!("no se pudo iniciar capy-web: {e}")));
                return;
            }
        };
        let stdout = child.stdout.take();
        let mut stderr = child.stderr.take();
        let _ = spawned_tx.send(Ok((child.id() as i32, child.stdin.take())));
        // Keeps draining stdout after the URL so capy-web never blocks on a full pipe.
        let ready_tx = url_tx.clone();
        let reader = std::thread::spawn(move || {
            let mut sent = None;
            for line in stdout.into_iter().flat_map(|o| BufReader::new(o).lines().map_while(Result::ok)) {
                let Some(url) = ready_url(&line) else { continue };
                if sent.is_none() {
                    let _ = ready_tx.send(Ok(url.clone()));
                    sent = Some(url);
                } else {
                    *renewed_later.lock().unwrap_or_else(|e| e.into_inner()) = capy_core::tunnel::token_of(&url).map(str::to_owned);
                }
            }
            sent
        });
        let mut why = String::new();
        if let Some(err) = stderr.as_mut() {
            let _ = err.read_to_string(&mut why);
        }
        let _ = child.wait();
        done.store(true, Ordering::SeqCst);
        match reader.join().ok().flatten() {
            // A tunnel to this capy-web would forward a dead (or reused) port.
            Some(url) => its_tunnel.stop_for(&url),
            None => {
                let why = why.lines().last().unwrap_or("terminó sin decir por qué").trim().to_owned();
                let _ = url_tx.send(Err(format!("capy-web no arrancó: {why}")));
            }
        }
    }).map_err(|e| e.to_string())?;
    let (pid, stdin) = spawned_rx.recv().map_err(|e| e.to_string())??;
    let url = match url_rx.recv_timeout(READY_TIMEOUT) {
        Ok(Ok(url)) => url,
        Ok(Err(why)) => return Err(why),
        _ => {
            Running { pid, exited, info: WebServe { url: String::new(), port, host, origin }, renewed, stdin: None }.stop();
            return Err("capy-web no respondió a tiempo".into());
        }
    };
    Ok(Running { pid, exited, info: WebServe { url, port, host, origin }, renewed, stdin })
}

#[tauri::command]
pub async fn web_serve_stop(server: State<'_, WebServer>, tunnel: State<'_, crate::webtunnel::WebTunnel>) -> Result<(), String> {
    let handle = tunnel.inner().clone();
    tauri::async_runtime::spawn_blocking(move || handle.stop()).await.map_err(|e| e.to_string())?;
    let Some(running) = lock(&server).take() else { return Ok(()) };
    running.stop();
    // Until it has cleaned up and freed its port, so "Iniciar" right after works.
    let exited = running.exited.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !exited.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// Makes the capy-web at `web_url` serve only the origin of `url` (a tunnel that came up) and
/// drop every connection from another one.
pub fn pin_origin(server: &WebServer, web_url: &str, url: &str) -> Result<(), String> {
    use std::io::Write;
    let origin = capy_core::tunnel::origin_of(url).ok_or("URL del túnel no válida")?;
    let mut slot = lock(server);
    let running = slot.as_mut().filter(|r| !r.exited.load(Ordering::SeqCst) && r.info.url == web_url).ok_or("capy-web se detuvo")?;
    let stdin = running.stdin.as_mut().ok_or("capy-web no acepta órdenes")?;
    writeln!(stdin, "origin {origin}").and_then(|_| stdin.flush()).map_err(|e| format!("capy-web no respondió: {e}"))?;
    running.info.origin = origin;
    Ok(())
}

pub fn code_url(origin: &str, code: &str) -> String {
    format!("{origin}/#otk={code}")
}

/// Registers a one-time code through capy-web's stdin and returns the URL on its pinned origin.
fn register_code(server: &WebServer) -> Result<String, String> {
    use std::io::Write;
    let mut slot = lock(server);
    let running = slot.as_mut().filter(|r| !r.exited.load(Ordering::SeqCst)).ok_or("capy-web no está activo")?;
    let code = one_time_code()?;
    let stdin = running.stdin.as_mut().ok_or("capy-web no acepta códigos de un solo uso")?;
    writeln!(stdin, "otk {code}").and_then(|_| stdin.flush()).map_err(|e| format!("capy-web no respondió: {e}"))?;
    Ok(code_url(&running.info.origin, &code))
}

/// Opens the running capy-web in the browser with a one-time code instead of the token: the URL
/// goes through xdg-open's command line, readable by every local user; the code works once,
/// within a minute, and the page then receives a token of its own over the WebSocket.
#[tauri::command]
pub fn web_serve_open(server: State<WebServer>) -> Result<(), String> {
    crate::git::open_url(register_code(&server)?)
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct OneTimeCode {
    pub url: String,
    pub seconds: u64,
}

/// A one-time code for the QR of a phone: capy-web serves it once, within a minute.
#[tauri::command]
pub fn web_serve_code(server: State<WebServer>) -> Result<OneTimeCode, String> {
    Ok(OneTimeCode { url: register_code(&server)?, seconds: 60 })
}

fn one_time_code() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ready_line_is_the_url_with_its_token() {
        assert_eq!(ready_url("  http://127.0.0.1:7474/#token=abc").as_deref(), Some("http://127.0.0.1:7474/#token=abc"));
        assert_eq!(ready_url("capy-web escuchando en http://127.0.0.1:7474"), None);
        assert_eq!(ready_url("Abre esta URL (o reenvía el puerto por SSH: ssh -L 7474:127.0.0.1:7474 <host>):"), None);
    }

    #[test]
    fn the_url_has_the_token_that_is_good_now() {
        let url = || "https://capy.example.com/#token=old".to_owned();
        assert_eq!(replace_token(url(), None), url());
        assert_eq!(replace_token(url(), Some("new")), "https://capy.example.com/#token=new");
        assert_eq!(replace_token("http://localhost:3000".into(), Some("new")), "http://localhost:3000");
    }

    #[test]
    fn the_qr_url_carries_the_code_on_the_pinned_origin() {
        assert_eq!(code_url("https://capy.example.com", "c0de"), "https://capy.example.com/#otk=c0de");
        assert_eq!(code_url("http://127.0.0.1:7474", "c0de"), "http://127.0.0.1:7474/#otk=c0de");
    }

    #[test]
    fn a_taken_port_is_told_apart_from_other_failures() {
        assert!(port_in_use("capy-web no arrancó: capy-web: no se pudo escuchar en 127.0.0.1:7474: Address already in use (os error 98)"));
        assert!(!port_in_use("capy-web no arrancó: capy-web: no se pudo escuchar en 127.0.0.1:7474: Permission denied (os error 13)"));
        assert!(!port_in_use("capy-web no respondió a tiempo"));
    }

    #[test]
    fn listens_on_loopback_or_the_tailscale_ip_only() {
        assert_eq!(bind_host(None).unwrap(), "127.0.0.1");
        assert_eq!(bind_host(Some(" ")).unwrap(), "127.0.0.1");
        assert_eq!(bind_host(Some("100.101.102.103")).unwrap(), "100.101.102.103");
        for bad in ["0.0.0.0", "192.168.1.10", "::", "capy.example.com", "100.128.0.1"] {
            assert!(bind_host(Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_development_build_serves_the_repository_bundle() {
        let root = std::env::temp_dir().join(format!("capy-webserve-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("app/dist")).unwrap();
        std::fs::create_dir_all(root.join("target/release")).unwrap();
        let exe = root.join("target/release/capy");
        assert_eq!(dev_dist(&exe), None, "no bundle built yet");
        std::fs::write(root.join("app/dist/index.html"), "<html>").unwrap();
        // A release never serves a bundle found by walking up from its binary.
        let expected = option_env!("CAPY_RELEASE").is_none().then(|| root.join("app/dist"));
        assert_eq!(dev_dist(&exe), expected);
        let _ = std::fs::remove_dir_all(&root);
    }
}
