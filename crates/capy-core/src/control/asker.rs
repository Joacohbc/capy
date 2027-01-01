//! The process that asked in a terminal: parsing `/proc/<pid>/stat` and checking who is in front.

use serde::{Deserialize, Serialize};
use std::path::Path;

const MAX_STEPS: usize = 64;

/// The fields of a process that tell whether it still runs in front of its terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stat {
    /// It ended, and nobody took note yet.
    pub is_dead: bool,
    pub parent: u32,
    pub front: i64,
    pub started: u64,
}

/// A process, named by its pid and its start time (so a reused pid is another process).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Process {
    pub pid: u32,
    pub started: u64,
}

impl Process {
    /// The one that has that number now.
    pub fn of(pid: u32) -> Option<Self> {
        Some(Self { pid, started: stat_of(pid)?.started })
    }
}

/// Reads the fields of a `/proc/<pid>/stat` line after the command name, which may hold spaces and parentheses.
pub fn parse_stat(line: &str) -> Option<Stat> {
    let rest = line.rsplit_once(')')?.1;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let at = |index: usize| fields.get(index).copied()?.parse::<i64>().ok();
    let parent = u32::try_from(at(1)?).ok()?;
    let is_dead = matches!(*fields.first()?, "Z" | "X");
    let front = at(5)?;
    let started = fields.get(19)?.parse().ok()?;
    Some(Stat { is_dead, parent, front, started })
}

fn stat_of(pid: u32) -> Option<Stat> {
    if pid == 0 {
        return None;
    }
    let text = std::fs::read_to_string(Path::new("/proc").join(pid.to_string()).join("stat")).ok()?;
    parse_stat(&text)
}

/// The foreground process of the terminal of capy that `peer` runs in: the one of the program that
/// `capyd` started. An agent can run its commands in other terminals inside of it.
pub fn in_front_of(peer: u32, capyd: u32) -> Option<Process> {
    let mut stat = stat_of(peer)?;
    for _ in 0..MAX_STEPS {
        if stat.parent == capyd {
            return Process::of(u32::try_from(stat.front).ok()?);
        }
        stat = stat_of(stat.parent)?;
    }
    None
}

/// Whether `process` still exists with the same start time and is the foreground group of its terminal.
pub fn is_in_front(process: &Process) -> bool {
    let Some(stat) = stat_of(process.pid) else { return false };
    !stat.is_dead && stat.started == process.started && stat.front == i64::from(process.pid)
}
