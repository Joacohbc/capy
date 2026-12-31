//! Plugin command runner shared by the UI (local) and the remote workspace worker: `argv` only,
//! capped output, a timeout, and children that never outlive the thread waiting on them.

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub const MAX_STDOUT: usize = 4 * 1024 * 1024;
pub const MAX_STDERR: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecResult {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Finds a program on PATH plus the places user-level installers put binaries, since a desktop
/// launch or a non-login SSH session often has a shorter PATH than the login shell.
pub fn resolve_program(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return Some(PathBuf::from(name));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let path: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    path.into_iter().chain(user_bin_dirs(&home)).map(|d| d.join(name)).find(|p| p.is_file())
}

/// Folders where user-level installers put binaries. Many of them only extend PATH in the interactive
/// shell's rc file (opencode, pnpm), which neither the desktop session nor capy ever reads.
fn user_bin_dirs(home: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![
        home.join(".local/bin"),
        home.join(".cargo/bin"),
        home.join(".bun/bin"),
        home.join(".volta/bin"),
        home.join(".opencode/bin"),
        home.join(".npm-global/bin"),
        home.join(".local/share/pnpm"),
        home.join(".local/share/pnpm/bin"),
        PathBuf::from("/usr/local/bin"),
    ];
    for managed in [home.join(".nvm/versions/node"), home.join(".local/share/fnm/node-versions")] {
        if let Ok(entries) = std::fs::read_dir(&managed) {
            let mut versions: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            versions.sort();
            for v in versions.into_iter().rev() {
                dirs.push(v.join("bin"));
                dirs.push(v.join("installation/bin"));
            }
        }
    }
    dirs
}

/// Most program names one `installed` call checks.
pub const MAX_PROGRAM_QUERIES: usize = 64;

/// Which of `names` [`resolve_program`] finds, in input order. Only bare names (letters, digits, `.`, `_`,
/// `-`): a path or anything else is never looked up, so the caller cannot probe arbitrary files.
pub fn installed(names: &[String]) -> Vec<String> {
    let bare = |n: &str| !n.is_empty() && n.len() <= 64 && n.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) && !n.starts_with('.');
    names.iter().take(MAX_PROGRAM_QUERIES).filter(|n| bare(n) && resolve_program(n).is_some()).cloned().collect()
}

/// Command that dies with the thread waiting on it (`PR_SET_PDEATHSIG`). Without this a worker
/// that exits (window closed, link dropped, reconnect) orphans in-flight commands to PID 1, and
/// slow ones such as `docker ps` pile up on the server poll after poll.
pub fn command(program: &Path, args: &[String]) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = program.parent().filter(|d| !d.as_os_str().is_empty()) {
        // Scripts with `#!/usr/bin/env node` resolve their interpreter from PATH.
        let path = std::env::var_os("PATH").unwrap_or_default();
        let joined = std::env::join_paths(std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&path))).unwrap_or(path);
        cmd.env("PATH", joined);
    }
    crate::env::scrub_agent_markers(&mut cmd);
    crate::env::scrub_tool_flags(program, &mut cmd);
    unsafe {
        cmd.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    cmd
}

pub fn run(argv: &[String], cwd: Option<&str>, timeout: Duration) -> Result<ExecResult, String> {
    let name = argv.first().ok_or("argv vacío")?;
    let program = resolve_program(name).ok_or_else(|| format!("no se encontró «{name}»"))?;
    let mut cmd = command(&program, &argv[1..]);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    capture(cmd, name, timeout)
}

/// Runs what [`command`] made, with its caps and a timeout.
pub fn capture(mut cmd: Command, name: &str, timeout: Duration) -> Result<ExecResult, String> {
    let mut child = cmd.spawn().map_err(|e| format!("{name}: {e}"))?;
    let mut out = child.stdout.take().ok_or("sin stdout")?;
    let mut err = child.stderr.take().ok_or("sin stderr")?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut out).take(MAX_STDOUT as u64).read_to_end(&mut buf);
        buf
    });
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut err).take(MAX_STDERR as u64).read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    // Most commands end in a few milliseconds.
    let mut pause = Duration::from_millis(1);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(status);
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(20));
    };
    let stdout = String::from_utf8_lossy(&reader.join().unwrap_or_default()).into_owned();
    let stderr = String::from_utf8_lossy(&err_reader.join().unwrap_or_default()).into_owned();
    match status {
        Some(s) => Ok(ExecResult { code: s.code(), stdout, stderr }),
        None => Err(format!("{name} tardó más de {} s", timeout.as_secs())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_finds_bare_names_only() {
        let names: Vec<String> = ["sh", "no-such-program-capy-test", "/bin/sh", "../sh", ".hidden", ""].iter().map(|s| s.to_string()).collect();
        assert_eq!(installed(&names), vec!["sh".to_string()]);
        let many: Vec<String> = std::iter::repeat("sh".to_string()).take(MAX_PROGRAM_QUERIES + 10).collect();
        assert_eq!(installed(&many).len(), MAX_PROGRAM_QUERIES);
    }

    #[test]
    fn looks_in_installer_folders_that_only_the_shell_rc_adds_to_path() {
        let dirs = user_bin_dirs(Path::new("/home/u"));
        for dir in [".opencode/bin", ".npm-global/bin", ".local/share/pnpm", ".local/share/pnpm/bin"] {
            assert!(dirs.contains(&Path::new("/home/u").join(dir)), "{dir}");
        }
    }

    #[test]
    fn runs_argv_without_a_shell_and_caps_time() {
        let ok = run(&["echo".into(), "a;b $HOME".into()], None, Duration::from_secs(5)).unwrap();
        assert_eq!((ok.code, ok.stdout.as_str()), (Some(0), "a;b $HOME\n"));
        let slow = run(&["sleep".into(), "5".into()], None, Duration::from_millis(200)).unwrap_err();
        assert!(slow.contains("tardó"), "{slow}");
        assert!(run(&["capy-no-such-program".into()], None, Duration::from_secs(1)).is_err());
    }

    #[test]
    fn children_die_with_the_thread_that_spawned_them() {
        let pid = std::thread::spawn(|| command(Path::new("sleep"), &["30".to_owned()]).spawn().unwrap().id() as i32)
            .join()
            .unwrap();
        let start = Instant::now();
        // Reap it if it is our zombie; `kill(pid, 0)` fails once it is gone.
        while unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) } == 0 && unsafe { libc::kill(pid, 0) } == 0 {
            assert!(start.elapsed() < Duration::from_secs(5), "child outlived the thread that spawned it");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
