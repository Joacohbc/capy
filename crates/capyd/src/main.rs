//! `capyd`: owns PTYs and terminal state so terminals outlive the capy UI.

mod agents;
mod recovery;
mod server;
mod session;

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use server::Hub;

const DEFAULT_SCROLLBACK: usize = 10_000;
const DEFAULT_IDLE_EXIT_SECS: u64 = 60;
const STDIO_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_shutdown_signal(_sig: libc::c_int) {
    SHUTDOWN_REQUESTED.store(true, Ordering::SeqCst);
    server::SHUTDOWN_SIGNALED.store(true, Ordering::SeqCst);
}

fn install_signal_handlers() {
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = on_shutdown_signal as *const () as usize;
        libc::sigemptyset(&mut sa.sa_mask);
        sa.sa_flags = libc::SA_RESTART;
        for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaction(sig, &sa, std::ptr::null_mut());
        }
    }
}

struct Args {
    socket: PathBuf,
    state_dir: PathBuf,
    scrollback: usize,
    idle_exit: Duration,
    stdio: bool,
}

const USAGE: &str = "capyd: the capy daemon. It owns every terminal (PTY) so they survive the UI
closing, crashing or updating. capy and capy-web start it when needed; you rarely run it by hand.

usage: capyd [options]

  --socket <path>          Unix socket to serve (default: $XDG_RUNTIME_DIR/capy/capyd.sock)
  --state-dir <path>       where saved sessions and scrollback go
                           (default: $XDG_STATE_HOME/capy/terminals)
  --scrollback <lines>     lines kept per terminal (default: 10000)
  --idle-exit-secs <s>     exit after this long with no terminals and no clients (default: 60)
  --stdio                  bridge stdin/stdout to the socket, starting the daemon if needed (SSH)
  --workspace-stdio        run the file/git/search worker on stdin/stdout (SSH)
  --protocol-version       print the terminal protocol version and exit
  --workspace-rpc-version  print the workspace worker version and exit
  --version                print the version and exit
  --help, -h               show this help and exit

Stopping capyd closes every terminal and agent it runs.";

fn parse_args() -> Args {
    let mut args = Args {
        socket: capy_proto::default_socket_path(),
        state_dir: recovery::default_recovery_dir(),
        scrollback: DEFAULT_SCROLLBACK,
        idle_exit: Duration::from_secs(DEFAULT_IDLE_EXIT_SECS),
        stdio: false,
    };
    // Before anything that could start a daemon: asking for help must never take the socket.
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        std::process::exit(0);
    }
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("capyd {}", env!("CARGO_PKG_VERSION"));
        std::process::exit(0);
    }
    if std::env::args().any(|a| a == "--protocol-version") {
        // The updater and SSH probe ask capyd which protocol it speaks before connecting.
        println!("{}", capy_proto::PROTOCOL_VERSION);
        std::process::exit(0);
    }
    if std::env::args().any(|a| a == "--workspace-rpc-version") {
        println!("{}", capy_rpc::WORKSPACE_RPC_VERSION);
        std::process::exit(0);
    }
    if std::env::args().any(|a| a == "--workspace-stdio") {
        capy_rpc::server::serve_stdio(io::stdin(), io::stdout());
        std::process::exit(0);
    }
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--stdio" => args.stdio = true,
            "--socket" => args.socket = it.next().unwrap_or_default().into(),
            "--state-dir" => args.state_dir = it.next().unwrap_or_default().into(),
            "--scrollback" => args.scrollback = it.next().unwrap_or_default().parse().unwrap_or(DEFAULT_SCROLLBACK),
            "--idle-exit-secs" => {
                args.idle_exit = Duration::from_secs(it.next().unwrap_or_default().parse().unwrap_or(DEFAULT_IDLE_EXIT_SECS));
            }
            other => eprintln!("capyd: ignoring unknown flag {other}"),
        }
    }
    args
}

fn main() {
    let args = parse_args();
    if args.stdio {
        if let Err(e) = run_stdio_bridge(&args) {
            eprintln!("capyd --stdio: {e}");
            std::process::exit(1);
        }
        return;
    }
    let Some(dir) = args.socket.parent().map(Path::to_path_buf) else {
        eprintln!("capyd: invalid socket path");
        std::process::exit(2);
    };
    if let Err(e) = prepare_dir(&dir) {
        eprintln!("capyd: cannot prepare {}: {e}", dir.display());
        std::process::exit(2);
    }
    let Some(_lock) = acquire_lock(&dir.join("capyd.lock")) else {
        eprintln!("capyd: another daemon owns {}", dir.display());
        return;
    };
    if UnixStream::connect(&args.socket).is_ok() {
        eprintln!("capyd: already running at {}", args.socket.display());
        return;
    }
    let _ = fs::remove_file(&args.socket);
    let listener = match UnixListener::bind(&args.socket) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("capyd: bind {}: {e}", args.socket.display());
            std::process::exit(2);
        }
    };
    let _ = fs::set_permissions(&args.socket, fs::Permissions::from_mode(0o600));
    let _ = fs::write(dir.join("capyd.pid"), std::process::id().to_string());
    eprintln!("capyd {} listening on {}", env!("CARGO_PKG_VERSION"), args.socket.display());

    install_signal_handlers();
    let hub = Hub::new(args.scrollback, args.state_dir);
    std::thread::spawn({
        let hub = hub.clone();
        let socket = args.socket.clone();
        move || {
            let mut ticks = 0u32;
            loop {
                std::thread::sleep(Duration::from_millis(50));
                if SHUTDOWN_REQUESTED.load(Ordering::Acquire) {
                    eprintln!("capyd: shutdown signal received, saving sessions");
                    hub.shutdown();
                    let _ = fs::remove_file(&socket);
                    std::process::exit(0);
                }
                ticks = ticks.wrapping_add(1);
                if ticks % 20 == 0 && hub.is_idle_for(args.idle_exit) {
                    eprintln!("capyd: idle, exiting");
                    let _ = fs::remove_file(&socket);
                    std::process::exit(0);
                }
            }
        }
    });

    std::thread::Builder::new()
        .name("capyd-agents".into())
        .spawn({
            let hub = hub.clone();
            move || loop {
                std::thread::sleep(agents::TICK);
                hub.tick_agents();
            }
        })
        .expect("agent detector thread");

    for stream in listener.incoming().flatten() {
        if !same_user(&stream) {
            eprintln!("capyd: rejected connection from another user");
            continue;
        }
        let hub = hub.clone();
        std::thread::spawn(move || hub.serve(stream));
    }
}

fn prepare_dir(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
}

fn acquire_lock(path: &Path) -> Option<File> {
    let file = File::create(path).ok()?;
    let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    locked.then_some(file)
}

fn same_user(stream: &UnixStream) -> bool {
    let mut cred = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let ok = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut len,
        )
    } == 0;
    ok && cred.uid == unsafe { libc::getuid() }
}

/// Connects to the local `capyd` socket (spawning a detached daemon via `setsid` if absent) and
/// proxies raw `capy-proto` bytes between stdin/stdout and the socket. Used over SSH tunnels.
fn run_stdio_bridge(args: &Args) -> io::Result<()> {
    let stream = connect_or_spawn_self(args)?;
    let mut sock_read = stream.try_clone()?;
    let mut sock_write = stream;
    let to_sock = std::thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        let mut buf = [0u8; 64 * 1024];
        while let Ok(n) = stdin.read(&mut buf) {
            if n == 0 || sock_write.write_all(&buf[..n]).is_err() {
                break;
            }
        }
        let _ = sock_write.shutdown(Shutdown::Write);
    });
    // Flush stdout after every chunk: Rust's `Stdout` is line-buffered, which would stall binary
    // `postcard` frames that do not contain a `\n` byte.
    let mut stdout = io::stdout().lock();
    let mut buf = [0u8; 64 * 1024];
    while let Ok(n) = sock_read.read(&mut buf) {
        if n == 0 || stdout.write_all(&buf[..n]).is_err() || stdout.flush().is_err() {
            break;
        }
    }
    let _ = sock_read.shutdown(Shutdown::Both);
    let _ = to_sock.join();
    Ok(())
}

fn connect_or_spawn_self(args: &Args) -> io::Result<UnixStream> {
    if let Ok(stream) = UnixStream::connect(&args.socket) {
        return Ok(stream);
    }
    let exe = std::env::current_exe()?;
    let mut cmd = Command::new(exe);
    cmd.arg("--socket")
        .arg(&args.socket)
        .arg("--state-dir")
        .arg(&args.state_dir)
        .arg("--scrollback")
        .arg(args.scrollback.to_string())
        .arg("--idle-exit-secs")
        .arg(args.idle_exit.as_secs().to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let _child = cmd.spawn()?;
    let start = Instant::now();
    loop {
        match UnixStream::connect(&args.socket) {
            Ok(stream) => return Ok(stream),
            Err(e) if start.elapsed() > STDIO_CONNECT_TIMEOUT => {
                return Err(io::Error::new(io::ErrorKind::TimedOut, format!("cannot reach capyd: {e}")));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(25)),
        }
    }
}
