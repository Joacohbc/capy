//! `capy-web`: lightweight local HTTP + WebSocket bridge exposing the capy UI in a browser
//! against the running `capyd` daemon. Never embeds UI logic in `capyd`.

use std::path::PathBuf;

use capy_core::config::config_dir;
use capy_core::state::state_dir;
use capy_web::auth::{generate_token, validate_token};
use capy_web::state::WebState;
use capy_web::server::{self, ServerConfig};

const USAGE: &str = "usage: capy-web [--bind <addr>] [--port <port>] [--token <token>] [--dist <dir>] [--socket <path>]

  --bind <addr>    address to bind (default: 127.0.0.1)
  --port <port>    TCP port to listen on (default: 7474)
  --token <token>  session token (default: random 256-bit hex, or CAPY_WEB_TOKEN)
  --dist <dir>     path to built frontend assets (default: ./app/dist or sibling dist/)
  --socket <path>  capyd Unix socket path (default: $XDG_RUNTIME_DIR/capy/capyd.sock)
  --version        print the version
  --help           show this help";

fn find_dist_dir() -> PathBuf {
    if let Ok(env_dir) = std::env::var("CAPY_WEB_DIST") {
        if !env_dir.is_empty() {
            return PathBuf::from(env_dir);
        }
    }
    let candidates = [
        PathBuf::from("app/dist"),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("dist")))
            .unwrap_or_default(),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().and_then(|d| d.parent()).map(|d| d.join("share/capy/dist")))
            .unwrap_or_default(),
        // Where install.sh puts it when XDG_DATA_HOME is not ~/.local/share.
        std::env::var_os("XDG_DATA_HOME").map(|d| PathBuf::from(d).join("capy/dist")).unwrap_or_default(),
    ];
    for c in candidates {
        if c.join("index.html").is_file() {
            return c;
        }
    }
    PathBuf::from("app/dist")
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
    let state = WebState::new(socket, config_dir(), state_dir());
    let cleanup_state = state.clone();
    let bind_addr = format!("{bind}:{port}");

    let running = server::start(&bind_addr, ServerConfig { token: token.clone(), dist_dir: dist_dir.clone(), state })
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
    println!("  http://{}/#token={}", running.addr, token);

    wait_for_stop(&signals);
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
