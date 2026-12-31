//! Which capy terminal a request comes from.

use std::path::Path;

const MAX_DEPTH: usize = 64;

/// The capy terminal that `pid` runs in: climbs its parents up to the program that `capyd` started
/// and reads the id it was given. The caller's own `CAPY_SESSION_ID` is not proof: a background
/// service keeps the one of whatever terminal started it. The program `capyd` started can change its
/// own too (`exec env …`), so an id that two of them claim is nobody's.
pub fn session_of(pid: i32, capyd: i32) -> Option<u64> {
    session_in(Path::new("/proc"), pid, capyd)
}

fn session_in(proc: &Path, mut pid: i32, capyd: i32) -> Option<u64> {
    for _ in 0..MAX_DEPTH {
        let parent = parent_of(proc, pid)?;
        if parent == capyd {
            let id = session_id(proc, pid)?;
            return is_only_one(proc, pid, capyd, id).then_some(id);
        }
        if parent <= 1 {
            return None;
        }
        pid = parent;
    }
    None
}

fn is_only_one(proc: &Path, pid: i32, capyd: i32, id: u64) -> bool {
    let others = std::fs::read_dir(proc).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok());
    !others.filter(|&other| other != pid && parent_of(proc, other) == Some(capyd)).any(|other| session_id(proc, other) == Some(id))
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
}
