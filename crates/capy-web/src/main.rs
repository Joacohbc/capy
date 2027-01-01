//! `capy-web`: lightweight local HTTP + WebSocket bridge exposing the capy UI in a browser
//! against the running `capyd` daemon. Never embeds UI logic in `capyd`.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use capy_core::config::config_dir;
use capy_core::state::state_dir;
use capy_web::auth::{generate_token, validate_token};
use capy_web::state::WebState;
use capy_web::server::{self, ServerConfig};

const USAGE: &str = "capy-web: serves this machine's capy (terminals, agents, Spaces, editor, git) to a browser.

usage: capy-web [options]

It never starts by itself and keeps nothing running when it stops. Start it from here or from
the capy desktop app (the globe in the tab bar, or the palette: \"capy-web: abrir esta máquina
en un navegador…\"). It talks to the capyd of this machine and starts one if none is running.

options:
  --port <port>    TCP port to listen on (default: 7474)
  --bind <addr>    address to listen on (default: 127.0.0.1). Anything else is plain HTTP on the
                   network: use 127.0.0.1 plus an SSH tunnel, or a TLS proxy
  --token <token>  session token (default: a random 256-bit one each start). Visible in the
                   process list: prefer CAPY_WEB_TOKEN
  --dist <dir>     folder with the built UI (default: ./app/dist, <bin>/dist, <bin>/../share/capy/dist
                   or $XDG_DATA_HOME/capy/dist)
  --socket <path>  capyd socket (default: $XDG_RUNTIME_DIR/capy/capyd.sock)
  --origin <url>   serve only requests from this origin (scheme://host[:port]); the desktop
                   sets it, and changes it through stdin (`origin <url>`) when a tunnel is up
  --version        print the version
  --help, -h       show this help

environment:
  CAPY_WEB_TOKEN   token to use instead of a random one (at least 16 characters, [A-Za-z0-9_-])
  CAPY_WEB_DIST    same as --dist

open it:
  It prints a URL with the token after '#'. Open it in a browser; whoever has that URL controls
  your terminals, so do not share it. From another computer, forward the port first:
    ssh -L 7474:127.0.0.1:7474 <this machine>     then open the printed URL there

stop it:
  Ctrl+C (or SIGTERM). On the way out it deletes the files uploaded in that session and the
  browser's own state (~/.local/state/capy/web), keeping backups of unsaved files. Spaces and
  terminals belong to the machine and are not touched. The token dies with the process,
  or when you revoke all in Settings: then a new URL is printed. Linked browsers stay in the
  list (Settings) for 90 days (Settings changes it), or until they are revoked.

examples:
  capy-web                          listen on 127.0.0.1:7474 with a random token
  capy-web --port 8080              another port
  CAPY_WEB_TOKEN=... capy-web       a fixed token (so an open tab survives restarts)";

fn find_dist_dir() -> PathBuf {
    if let Ok(env_dir) = std::env::var("CAPY_WEB_DIST") {
        if !env_dir.is_empty() {
            return PathBuf::from(env_dir);
        }
    }
    let exe = std::env::current_exe().unwrap_or_default();
    let data_home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let candidates = capy_web::auth::dist_candidates(&exe, data_home.as_deref(), home.as_deref(), option_env!("CAPY_RELEASE").is_some());
    candidates.iter().find(|c| c.join("index.html").is_file()).cloned().unwrap_or_else(|| candidates[0].clone())
}

fn main() {
    let mut bind = String::from("127.0.0.1");
    let mut port: u16 = 7474;
    let mut token = std::env::var("CAPY_WEB_TOKEN").ok().filter(|v| !v.is_empty());
    // Before any thread starts: the capyd this server may launch, and every shell it runs, must
    // not inherit the token.
    // SAFETY: single-threaded at this point.
    unsafe { std::env::remove_var("CAPY_WEB_TOKEN") };
    let mut token_from_argv = false;
    let mut dist: Option<PathBuf> = None;
    let mut socket = capy_proto::default_socket_path();
    let mut origin: Option<String> = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bind" => bind = args.next().unwrap_or_else(|| die("--bind requiere una dirección")),
            "--port" => {
                let raw = args.next().unwrap_or_else(|| die("--port requiere un puerto"));
                port = raw.parse().unwrap_or_else(|_| die("puerto inválido"));
            }
            "--token" => {
                token = Some(args.next().unwrap_or_else(|| die("--token requiere un valor")));
                token_from_argv = true;
            }
            "--dist" => dist = Some(PathBuf::from(args.next().unwrap_or_else(|| die("--dist requiere una ruta")))),
            "--origin" => origin = Some(args.next().unwrap_or_else(|| die("--origin requiere una URL"))),
            "--socket" => socket = PathBuf::from(args.next().unwrap_or_else(|| die("--socket requiere una ruta"))),
            "--version" | "-V" => return println!("capy-web {}", env!("CARGO_PKG_VERSION")),
            "--help" | "-h" => return println!("{USAGE}"),
            other => die(&format!("opción desconocida: {other}\n\n{USAGE}")),
        }
    }

    let dist_dir = dist.unwrap_or_else(find_dist_dir);
    if !dist_dir.join("index.html").is_file() {
        eprintln!("capy-web: aviso: no se encontró index.html en {} (ejecuta `cd app && pnpm build` o pasa --dist)", dist_dir.display());
    }

    if token_from_argv {
        eprintln!("capy-web: aviso: --token es visible en la lista de procesos; prefiere CAPY_WEB_TOKEN o la generación automática");
    }
    let token = match token {
        Some(t) => {
            if let Err(e) = validate_token(&t) {
                die(&e);
            }
            t
        }
        None => generate_token(),
    };
    // SIGINT/SIGTERM (Ctrl+C, the desktop's "Detener", capy exiting) are taken by one thread
    // that cleans up first; blocked here, before any thread starts, so every thread inherits it.
    let signals = block_stop_signals();
    let state = WebState::with_screens(socket, config_dir(), state_dir(), capy_core::screens::default_dir());
    if let Some(origin) = origin.as_deref() {
        if !state.pin_origin(origin) {
            die(&format!("origen inválido: {origin}"));
        }
    }
    let cleanup_state = state.clone();
    let bind_addr = format!("{bind}:{port}");

    let running = server::start(&bind_addr, ServerConfig { token: token.clone(), dist_dir: dist_dir.clone(), state, patience: Default::default() })
        .unwrap_or_else(|e| die(&format!("no se pudo escuchar en {bind_addr}: {e}")));

    if !running.addr.ip().is_loopback() {
        eprintln!(
            "capy-web: ADVERTENCIA: escuchando en {} sin TLS; el tráfico (incluyendo sesiones de shell) viaja en texto plano. Usa 127.0.0.1 + túnel SSH o un proxy TLS.",
            running.addr
        );
    }

    println!("capy-web escuchando en http://{}", running.addr);
    println!("Abre esta URL (o reenvía el puerto por SSH: ssh -L {0}:127.0.0.1:{0} <host>):", running.addr.port());
    // In the fragment: the browser keeps it for this origin and never sends it in a request.
    let addr = running.addr;
    let url = move |token: &str| format!("  http://{addr}/#token={token}");
    let sessions = cleanup_state.sessions();
    // The desktop reads this line too, the first time and after the user revokes all.
    let is_first = AtomicBool::new(true);
    sessions.on_renewed(move |current| {
        // Nobody may be reading it any more: that must not stop the thread that revokes.
        let mut out = std::io::stdout();
        if !is_first.swap(false, Ordering::SeqCst) {
            let _ = writeln!(out, "Se revocaron todos los accesos: la URL de antes ya no sirve. La nueva es:");
        } else if current != token {
            eprintln!("capy-web: aviso: ese token se revocó, o no se pudo leer la lista de dispositivos para saberlo; se usa uno nuevo");
        }
        let _ = writeln!(out, "{}", url(current));
    });

    // The desktop that started this capy-web hands one-time codes for "Abrir" through stdin
    // (`otk <code>`), never on a command line other users can read.
    let otk_state = cleanup_state.clone();
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Some(code) = line.trim().strip_prefix("otk ") {
                otk_state.add_otk(code.trim());
            } else if let Some(url) = line.trim().strip_prefix("origin ") {
                // The medium changed (a tunnel came up): only its origin is served from now on.
                if !otk_state.pin_origin(url.trim()) {
                    eprintln!("capy-web: origen inválido: {}", url.trim());
                }
            }
        }
    });

    wait_for_stop(&signals);
    // No new connections while cleaning up.
    running.stop();
    let kept = cleanup_state.cleanup();
    if kept > 0 {
        eprintln!("capy-web: se conservan {kept} copias de archivos sin guardar del navegador");
    }
    std::process::exit(0);
}

fn block_stop_signals() -> libc::sigset_t {
    // SAFETY: plain signal-mask calls on a zeroed set, while the process is single-threaded.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGINT);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::sigaddset(&mut set, libc::SIGHUP);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        set
    }
}

fn wait_for_stop(set: &libc::sigset_t) {
    let mut sig = 0;
    // SAFETY: waits on the signals blocked above.
    unsafe { libc::sigwait(set, &mut sig) };
}

fn die(msg: &str) -> ! {
    eprintln!("capy-web: {msg}");
    std::process::exit(2);
}
