//! The process that asked in a terminal: parsing `/proc/<pid>/stat` and checking who is in front.

use serde::{Deserialize, Serialize};
use std::path::Path;

const MAX_STEPS: usize = 64;

/// The fields of a process that tell whether it still runs in front of its terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stat {
    pub parent: u32,
    pub terminal: i64,
    pub front: i64,
    pub started: u64,
}

/// A process, named by its pid and its start time (so a reused pid is another process).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Process {
    pub pid: u32,
    pub started: u64,
}

/// Reads the fields of a `/proc/<pid>/stat` line after the command name, which may hold spaces and parentheses.
pub fn parse_stat(line: &str) -> Option<Stat> {
    let rest = line.rsplit_once(')')?.1;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let at = |index: usize| fields.get(index).copied()?.parse::<i64>().ok();
    let parent = u32::try_from(at(1)?).ok()?;
    let terminal = at(4)?;
    let front = at(5)?;
    let started = fields.get(19)?.parse().ok()?;
    Some(Stat { parent, terminal, front, started })
}

fn stat_of(pid: u32) -> Option<Stat> {
    if pid == 0 {
        return None;
    }
    let text = std::fs::read_to_string(Path::new("/proc").join(pid.to_string()).join("stat")).ok()?;
    parse_stat(&text)
}

/// The foreground process of the terminal that `peer`, or one of its parents, runs in.
pub fn in_front_of(peer: u32) -> Option<Process> {
    let mut pid = peer;
    for _ in 0..MAX_STEPS {
        let stat = stat_of(pid)?;
        if stat.terminal != 0 {
            let front = u32::try_from(stat.front).ok().filter(|&front| front > 0)?;
            let foreground = stat_of(front)?;
            return Some(Process { pid: front, started: foreground.started });
        }
        if stat.parent == 0 || stat.parent == pid {
            return None;
        }
        pid = stat.parent;
    }
    None
}

/// Whether `process` still exists with the same start time and is the foreground group of its terminal.
pub fn is_in_front(process: &Process) -> bool {
    let Some(stat) = stat_of(process.pid) else { return false };
    stat.started == process.started && stat.front == i64::from(process.pid)
}
