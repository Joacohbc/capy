//! Which capy terminal a request comes from.

use std::path::Path;

const MAX_DEPTH: usize = 64;

/// opencode runs the commands of all its windows from one service, a child of the first one.
const SHARED: &str = "opencode";
pub const SHARED_HINT: &str = "opencode runs the commands of all its windows from one background service, so capy cannot tell which one this is: the user can start it with opencode --standalone";

/// The capy terminal that `pid` runs in: climbs its parents up to the program that `capyd` started
/// and reads the id it was given. The caller's own `CAPY_SESSION_ID` is not proof: a background
/// service keeps the one of whatever terminal started it. The program `capyd` started can change its
/// own too (`exec env …`), so an id that two of them claim is nobody's. Neither is a command of a
/// service that also works for a window outside of that terminal.
pub fn session_of(pid: i32, capyd: i32) -> Option<u64> {
    session_in(Path::new("/proc"), pid, capyd)
}

/// The command comes from a service that several windows can share.
pub fn is_from_service(pid: i32) -> bool {
    let proc = Path::new("/proc");
    ancestors(proc, pid).any(|pid| is_service(proc, pid))
}

/// `pid` and its parents, up to the first process.
fn ancestors(proc: &Path, pid: i32) -> impl Iterator<Item = i32> + '_ {
    std::iter::successors(Some(pid), move |&pid| parent_of(proc, pid).filter(|&parent| parent > 1)).take(MAX_DEPTH)
}

fn session_in(proc: &Path, pid: i32, capyd: i32) -> Option<u64> {
    let mut is_shared = false;
    for pid in ancestors(proc, pid) {
        is_shared |= is_service(proc, pid);
        if parent_of(proc, pid)? == capyd {
            let id = session_id(proc, pid)?;
            return (is_only_one(proc, pid, capyd, id) && !(is_shared && has_window_outside(proc, pid))).then_some(id);
        }
    }
    None
}

fn is_service(proc: &Path, pid: i32) -> bool {
    is_shared_program(proc, pid) && arguments(proc, pid).iter().any(|argument| argument == "--service")
}

/// Another window that can use the service, in another terminal of capy or anywhere else.
fn has_window_outside(proc: &Path, terminal: i32) -> bool {
    let is_window = |pid: i32| is_shared_program(proc, pid) && !arguments(proc, pid).iter().any(|argument| argument == "--service" || argument == "--standalone");
    processes(proc).any(|pid| is_window(pid) && !ancestors(proc, pid).any(|parent| parent == terminal))
}

fn is_shared_program(proc: &Path, pid: i32) -> bool {
    std::fs::read_to_string(proc.join(pid.to_string()).join("comm")).is_ok_and(|name| name.trim_end() == SHARED)
}

fn arguments(proc: &Path, pid: i32) -> Vec<String> {
    let bytes = std::fs::read(proc.join(pid.to_string()).join("cmdline")).unwrap_or_default();
    bytes.split(|b| *b == 0).map(|argument| String::from_utf8_lossy(argument).into_owned()).collect()
}

fn processes(proc: &Path) -> impl Iterator<Item = i32> {
    std::fs::read_dir(proc).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().to_str()?.parse().ok())
}

fn is_only_one(proc: &Path, pid: i32, capyd: i32, id: u64) -> bool {
    !processes(proc).filter(|&other| other != pid && parent_of(proc, other) == Some(capyd)).any(|other| session_id(proc, other) == Some(id))
}

fn parent_of(proc: &Path, pid: i32) -> Option<i32> {
    let stat = std::fs::read_to_string(proc.join(pid.to_string()).join("stat")).ok()?;
    // The program's name is in parentheses and may hold spaces and parentheses itself.
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

fn session_id(proc: &Path, pid: i32) -> Option<u64> {
    let environ = std::fs::read(proc.join(pid.to_string()).join("environ")).ok()?;
    let value = environ.split(|b| *b == 0).find_map(|entry| entry.strip_prefix(b"CAPY_SESSION_ID="))?;
    std::str::from_utf8(value).ok()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(proc: &Path, pid: i32, name: &str, parent: i32, session: Option<&str>) {
        let dir = proc.join(pid.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("stat"), format!("{pid} ({name}) S {parent} 1 1")).unwrap();
        std::fs::write(dir.join("environ"), session.map_or("A=1\0".into(), |id| format!("A=1\0CAPY_SESSION_ID={id}\0"))).unwrap();
    }

    #[test]
    fn the_terminal_comes_from_the_process_that_capyd_started() {
        let dir = std::env::temp_dir().join(format!("capy-caller-{}", std::process::id()));
        process(&dir, 50, "capyd", 1, None);
        process(&dir, 60, "zsh", 50, Some("7"));
        process(&dir, 61, "od) d (name", 60, Some("999"));
        process(&dir, 62, "capy", 61, None);
        process(&dir, 70, "opencode", 1, Some("7"));
        process(&dir, 71, "capy", 70, Some("7"));
        process(&dir, 80, "loop", 81, None);
        process(&dir, 81, "loop", 80, None);
        assert_eq!(session_in(&dir, 62, 50), Some(7), "through its parents, ignoring what they changed");
        assert_eq!(session_in(&dir, 60, 50), Some(7));
        assert_eq!(session_in(&dir, 71, 50), None, "a detached service only inherited the id");
        assert_eq!(session_in(&dir, 80, 50), None);
        process(&dir, 63, "zsh", 50, Some("8"));
        assert_eq!(session_in(&dir, 62, 50), Some(7));
        process(&dir, 64, "agent", 50, Some("7"));
        assert_eq!((session_in(&dir, 64, 50), session_in(&dir, 63, 50)), (None, Some(8)), "it took the id of another terminal");
        assert_eq!(session_in(&dir, 4040, 50), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_service_that_works_for_two_windows_is_of_no_terminal() {
        let dir = std::env::temp_dir().join(format!("capy-service-{}", std::process::id()));
        let opencode = |pid: i32, parent: i32, arguments: &str| {
            process(&dir, pid, "opencode", parent, None);
            std::fs::write(dir.join(pid.to_string()).join("comm"), "opencode\n").unwrap();
            std::fs::write(dir.join(pid.to_string()).join("cmdline"), format!("opencode {arguments}").replace(' ', "\0")).unwrap();
        };
        process(&dir, 50, "capyd", 1, None);
        process(&dir, 60, "zsh", 50, Some("7"));
        process(&dir, 70, "zsh", 50, Some("8"));
        opencode(61, 60, "mini");
        opencode(62, 61, "serve --service");
        process(&dir, 63, "capy", 62, None);
        assert_eq!(session_in(&dir, 63, 50), Some(7), "its only window");
        opencode(64, 60, "");
        opencode(71, 70, "--standalone");
        process(&dir, 72, "capy", 71, None);
        assert_eq!((session_in(&dir, 63, 50), session_in(&dir, 72, 50)), (Some(7), Some(8)), "the others do not use it");
        opencode(73, 70, "mini");
        assert_eq!((session_in(&dir, 63, 50), session_in(&dir, 72, 50)), (None, Some(8)));
        std::fs::remove_dir_all(dir.join("73")).unwrap();
        opencode(90, 1, "mini");
        assert_eq!(session_in(&dir, 63, 50), None, "one outside of capy also counts");
        assert!(ancestors(&dir, 63).any(|pid| is_service(&dir, pid)) && !ancestors(&dir, 72).any(|pid| is_service(&dir, pid)));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
