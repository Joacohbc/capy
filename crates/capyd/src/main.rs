//! `capyd`: owns PTYs and terminal state so terminals outlive the capy UI.

mod agents;
mod recovery;
mod server;
mod session;

use std::fs::{self, File};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use server::Hub;

const DEFAULT_SCROLLBACK: usize = 10_000;
const DEFAULT_IDLE_EXIT_SECS: u64 = 60;

static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_shutdown_signal(_sig: libc::c_int) {
    SHUTDOWN_REQUESTED.store(true, Ordering::SeqCst);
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
}

fn parse_args() -> Args {
    let mut args = Args {
        socket: capy_proto::default_socket_path(),
        state_dir: recovery::default_recovery_dir(),
        scrollback: DEFAULT_SCROLLBACK,
        idle_exit: Duration::from_secs(DEFAULT_IDLE_EXIT_SECS),
    };
    if std::env::args().any(|a| a == "--protocol-version") {
        // The updater asks a downloaded capyd which protocol it speaks before installing it.
        println!("{}", capy_proto::PROTOCOL_VERSION);
        std::process::exit(0);
    }
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let value = it.next().unwrap_or_default();
        match flag.as_str() {
            "--socket" => args.socket = value.into(),
            "--state-dir" => args.state_dir = value.into(),
            "--scrollback" => args.scrollback = value.parse().unwrap_or(DEFAULT_SCROLLBACK),
            "--idle-exit-secs" => args.idle_exit = Duration::from_secs(value.parse().unwrap_or(DEFAULT_IDLE_EXIT_SECS)),
            other => eprintln!("capyd: ignoring unknown flag {other}"),
        }
    }
    args
}

fn main() {
    let args = parse_args();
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
