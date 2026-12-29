//! System and port snapshots from `/proc` for the sidebar monitors.
//!
//! Processes are grouped by the application that launched them: each process walks up its
//! parents until the one just below a launcher (init, a session manager, a shell, capy itself),
//! so a browser's renderers or an agent's helpers count toward one row.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub const MAX_GROUPS: usize = 40;
pub const MAX_PORTS: usize = 64;
const PROBE_TIMEOUT: Duration = Duration::from_millis(250);
const MAX_PROBE_CACHE: usize = 256;
/// PSS needs a page-table walk per process, so it is refreshed less often than CPU.
const PSS_TTL: Duration = Duration::from_secs(30);

/// Parents that start other programs on the user's behalf; their children are separate apps.
const LAUNCHERS: &[&str] = &[
    "systemd", "init", "login", "sshd", "sudo", "su", "setsid", "nohup", "env", "dbus-daemon", "dbus-broker",
    "bash", "zsh", "sh", "dash", "fish", "nu", "tmux", "tmux: server", "zellij", "screen",
    "capyd", "herdr", "herdr-app", "hc", "gnome-shell", "gnome-session-b", "plasmashell", "kwin_x11",
    "kwin_wayland", "cinnamon", "cinnamon-sessio", "cinnamon-launch", "mutter", "xfce4-session", "xfce4-panel",
    "lightdm", "gdm-session-wor", "sddm-helper", "Xorg", "xdg-desktop-por", "kdeinit5", "krunner", "code",
    "gnome-terminal-", "kitty", "alacritty", "wezterm-gui", "konsole", "xterm", "tilix", "x-terminal-emul",
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProcStat {
    pub pid: u32,
    pub ppid: u32,
    pub comm: String,
    /// utime + stime, in clock ticks.
    pub ticks: u64,
    pub rss_pages: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProcGroup {
    pub name: String,
    /// Process name of the group's root, used to find its desktop icon.
    pub program: String,
    pub count: usize,
    /// Percent of one core, summed over the group (can exceed 100).
    pub cpu: f32,
    pub rss: u64,
    /// Proportional memory (PSS): shared pages split among the processes that map them, so
    /// groups add up to what the system really uses. Falls back to RSS for processes we may
    /// not inspect.
    pub mem: u64,
    #[serde(skip)]
    pub pids: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub cores: usize,
    /// Whole-machine CPU use, 0–100.
    pub cpu: f32,
    pub mem_total: u64,
    pub mem_used: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    pub groups: Vec<ProcGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Port {
    pub port: u16,
    /// "tcp" or "udp".
    pub proto: String,
    /// "local" (loopback only), "any" (all interfaces) or "ip" (one specific address).
    pub bind: String,
    /// Bound address as text ("127.0.0.1", "0.0.0.0", "172.17.0.1", "::"), shown when `bind` is "ip".
    pub addr: String,
    /// None when the socket belongs to a process we may not inspect (root/system services).
    pub pid: Option<u32>,
    pub name: String,
    /// Process name of the owning group's root (for its desktop icon).
    pub program: String,
    pub http: bool,
}

/// Keeps the previous tick counters so each sample reports CPU since the last one.
#[derive(Default)]
pub struct Sampler {
    last_total: u64,
    last_idle: u64,
    last_ticks: HashMap<u32, u64>,
    probes: HashMap<(u16, Option<u32>), bool>,
    pss: HashMap<u32, (Option<u64>, Instant)>,
}

impl Sampler {
    pub fn sample(&mut self) -> Snapshot {
        let page = page_size();
        let (total, idle, cores) = std::fs::read_to_string("/proc/stat").map(|t| parse_cpu(&t)).unwrap_or((0, 0, 1));
        let (mem_total, mem_used, swap_total, swap_used) = std::fs::read_to_string("/proc/meminfo").map(|t| parse_meminfo(&t)).unwrap_or_default();
        let procs = read_procs();
        let dt = total.saturating_sub(self.last_total);
        let cpu = if self.last_total == 0 || dt == 0 { 0.0 } else { 100.0 * (1.0 - idle.saturating_sub(self.last_idle) as f32 / dt as f32) };
        let per_core_dt = if dt == 0 { 0.0 } else { dt as f32 / cores.max(1) as f32 };
        let mut deltas = HashMap::with_capacity(procs.len());
        for p in &procs {
            let prev = self.last_ticks.get(&p.pid).copied();
            let delta = prev.map_or(0, |prev| p.ticks.saturating_sub(prev));
            deltas.insert(p.pid, if per_core_dt > 0.0 && self.last_total != 0 { 100.0 * delta as f32 / per_core_dt } else { 0.0 });
        }
        self.last_ticks = procs.iter().map(|p| (p.pid, p.ticks)).collect();
        self.last_total = total;
        self.last_idle = idle;
        let mut groups = group_processes(&procs, &deltas, page);
        self.fill_pss(&mut groups, &procs, page);
        Snapshot { cores, cpu: cpu.clamp(0.0, 100.0), mem_total, mem_used, swap_total, swap_used, groups }
    }

    /// Replaces each shown group's RSS-based `mem` with PSS, cached per pid for PSS_TTL.
    fn fill_pss(&mut self, groups: &mut [ProcGroup], procs: &[ProcStat], page: u64) {
        let live: HashMap<u32, u64> = procs.iter().map(|p| (p.pid, p.rss_pages * page)).collect();
        self.pss.retain(|pid, _| live.contains_key(pid));
        let now = Instant::now();
        for g in groups.iter_mut() {
            let mut total = 0;
            for pid in &g.pids {
                let fresh = self.pss.get(pid).filter(|(_, at)| now.duration_since(*at) < PSS_TTL).map(|(v, _)| *v);
                let pss = fresh.unwrap_or_else(|| {
                    let read = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok().and_then(|t| parse_pss(&t));
                    self.pss.insert(*pid, (read, now));
                    read
                });
                total += pss.unwrap_or_else(|| live.get(pid).copied().unwrap_or(0));
            }
            g.mem = total;
        }
    }

    /// Listening TCP and bound UDP ports with their owning process; HTTP-ness is probed once
    /// per TCP (port, pid).
    pub fn ports(&mut self) -> Vec<Port> {
        let mut listening: Vec<Listening> = Vec::new();
        for (file, proto) in [("/proc/net/tcp", "tcp"), ("/proc/net/tcp6", "tcp"), ("/proc/net/udp", "udp"), ("/proc/net/udp6", "udp")] {
            if let Ok(text) = std::fs::read_to_string(file) {
                listening.extend(parse_listening(&text, proto));
            }
        }
        // Prefer the widest bind when the same port is listed for v4 and v6.
        listening.sort_by_key(|l| (l.proto, l.port, bind_rank(l.bind)));
        listening.dedup_by_key(|l| (l.proto, l.port));
        listening.truncate(MAX_PORTS);
        let owners = socket_owners(&listening.iter().map(|l| l.inode).collect::<Vec<_>>());
        let procs: HashMap<u32, ProcStat> = read_procs().into_iter().map(|p| (p.pid, p)).collect();
        let mut out = Vec::new();
        for Listening { port, proto, bind, addr, inode } in listening {
            let pid = owners.get(&inode).copied();
            let program = pid.and_then(|pid| procs.get(&pid)).map(|p| group_root(p.pid, &procs)).unwrap_or_default();
            let name = if program.is_empty() { String::new() } else { app_label(&program) };
            if proto == "udp" {
                out.push(Port { port, proto: proto.into(), bind: bind.into(), addr, pid, name, program, http: false });
                continue;
            }
            let key = (port, pid);
            let http = match self.probes.get(&key) {
                Some(known) => *known,
                None => {
                    let found = probe_http(port);
                    if self.probes.len() >= MAX_PROBE_CACHE {
                        self.probes.clear();
                    }
                    self.probes.insert(key, found);
                    found
                }
            };
            out.push(Port { port, proto: proto.into(), bind: bind.into(), addr, pid, name, program, http });
        }
        out
    }
}

fn page_size() -> u64 {
    // SAFETY: sysconf has no preconditions.
    let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if size > 0 { size as u64 } else { 4096 }
}

/// `/proc/stat` → (total ticks, idle ticks, core count).
pub fn parse_cpu(text: &str) -> (u64, u64, usize) {
    let mut total = 0;
    let mut idle = 0;
    let mut cores = 0;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("cpu ") {
            let values: Vec<u64> = rest.split_whitespace().filter_map(|v| v.parse().ok()).collect();
            total = values.iter().take(8).sum();
            idle = values.get(3).copied().unwrap_or(0) + values.get(4).copied().unwrap_or(0);
        } else if line.starts_with("cpu") {
            cores += 1;
        }
    }
    (total, idle, cores.max(1))
}

/// `/proc/meminfo` → (total, used, swap total, swap used) in bytes; used excludes caches.
pub fn parse_meminfo(text: &str) -> (u64, u64, u64, u64) {
    let mut values = HashMap::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(key), Some(value)) = (parts.next(), parts.next()) {
            if let Ok(kb) = value.parse::<u64>() {
                values.insert(key.trim_end_matches(':').to_string(), kb * 1024);
            }
        }
    }
    let get = |k: &str| values.get(k).copied().unwrap_or(0);
    let total = get("MemTotal");
    let available = values.get("MemAvailable").copied().unwrap_or_else(|| get("MemFree") + get("Buffers") + get("Cached"));
    let swap_total = get("SwapTotal");
    (total, total.saturating_sub(available), swap_total, swap_total.saturating_sub(get("SwapFree")))
}

/// `/proc/<pid>/stat` → stat; the comm may contain spaces and parentheses.
pub fn parse_stat(pid: u32, text: &str, rss_pages: u64) -> Option<ProcStat> {
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    let comm = text[open + 1..close].to_string();
    let fields: Vec<&str> = text[close + 1..].split_whitespace().collect();
    // After the comm: state(0) ppid(1) ... utime(11) stime(12).
    let ppid = fields.get(1)?.parse().ok()?;
    let utime: u64 = fields.get(11)?.parse().ok()?;
    let stime: u64 = fields.get(12)?.parse().ok()?;
    Some(ProcStat { pid, ppid, comm, ticks: utime + stime, rss_pages })
}

fn read_procs() -> Vec<ProcStat> {
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
        let rss = std::fs::read_to_string(format!("/proc/{pid}/statm"))
            .ok()
            .and_then(|t| t.split_whitespace().nth(1).and_then(|v| v.parse().ok()))
            .unwrap_or(0);
        if let Some(mut p) = parse_stat(pid, &stat, rss) {
            if p.comm == "node" || p.comm.starts_with("python") || p.comm == "java" {
                p.comm = script_name(pid).unwrap_or(p.comm);
            }
            out.push(p);
        }
    }
    out
}

/// Interpreter-launched programs are known by their script (`node .../claude` → claude).
fn script_name(pid: u32) -> Option<String> {
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    cmdline
        .split(|b| *b == 0)
        .skip(1)
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .find(|a| !a.starts_with('-') && !a.is_empty())
        .map(|a| {
            let base = a.rsplit('/').next().unwrap_or(&a).to_string();
            base.trim_end_matches(".js").trim_end_matches(".mjs").trim_end_matches(".py").to_string()
        })
}

fn is_launcher(comm: &str) -> bool {
    LAUNCHERS.contains(&comm)
}

/// The process just below the nearest launcher in `pid`'s ancestry.
fn group_root(pid: u32, procs: &HashMap<u32, ProcStat>) -> String {
    let mut current = match procs.get(&pid) {
        Some(p) => p,
        None => return String::new(),
    };
    for _ in 0..64 {
        let Some(parent) = procs.get(&current.ppid) else { break };
        if parent.pid <= 1 || is_launcher(&parent.comm) {
            break;
        }
        current = parent;
    }
    current.comm.clone()
}

/// Friendly names for common process roots; everything else keeps its process name.
pub fn app_label(root: &str) -> String {
    let lower = root.to_lowercase();
    if let Some(agent) = capy_agents::catalog().iter().find(|agent| agent.id == lower || agent.matches.iter().any(|name| name == &lower)) {
        return agent.label.clone();
    }
    let label = match lower.as_str() {
        r if r.starts_with("vivaldi") => "Vivaldi",
        r if r.starts_with("chrome") || r.starts_with("google-chrome") => "Chrome",
        r if r.starts_with("chromium") => "Chromium",
        r if r.starts_with("firefox") || r == "isolated web co" || r == "web content" => "Firefox",
        r if r.starts_with("brave") => "Brave",
        "gemini" => "Gemini",
        "cargo" | "rustc" | "rust-analyzer" | "clippy-driver" => "Rust",
        r if r.starts_with("dockerd") || r.starts_with("containerd") || r == "docker-proxy" || r == "runc" => "Docker",
        r if r.starts_with("webkit") => "WebKit",
        "beam.smp" => "Erlang",
        "gradle" | "gradlew" => "Gradle",
        _ => return root.to_string(),
    };
    label.to_string()
}

pub fn group_processes(procs: &[ProcStat], cpu: &HashMap<u32, f32>, page: u64) -> Vec<ProcGroup> {
    let by_pid: HashMap<u32, ProcStat> = procs.iter().map(|p| (p.pid, p.clone())).collect();
    let mut groups: HashMap<String, ProcGroup> = HashMap::new();
    for p in procs {
        if p.pid <= 2 || p.ppid == 2 || is_launcher(&p.comm) {
            continue;
        }
        let root = group_root(p.pid, &by_pid);
        let name = app_label(&root);
        let g = groups.entry(name.clone()).or_insert(ProcGroup { name, program: root, count: 0, cpu: 0.0, rss: 0, mem: 0, pids: Vec::new() });
        g.count += 1;
        g.cpu += cpu.get(&p.pid).copied().unwrap_or(0.0);
        g.rss += p.rss_pages * page;
        g.mem += p.rss_pages * page;
        g.pids.push(p.pid);
    }
    let mut list: Vec<ProcGroup> = groups.into_values().collect();
    list.sort_by(|a, b| b.rss.cmp(&a.rss));
    let mut top: Vec<ProcGroup> = list.iter().take(MAX_GROUPS / 2).cloned().collect();
    let mut by_cpu = list;
    by_cpu.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
    for g in by_cpu.into_iter().take(MAX_GROUPS / 2) {
        if !top.iter().any(|t| t.name == g.name) {
            top.push(g);
        }
    }
    top
}

/// `Pss:` line of /proc/<pid>/smaps_rollup, in bytes.
pub fn parse_pss(text: &str) -> Option<u64> {
    text.lines().find_map(|l| l.strip_prefix("Pss:")).and_then(|v| v.split_whitespace().next()).and_then(|kb| kb.parse::<u64>().ok()).map(|kb| kb * 1024)
}

#[derive(Debug, PartialEq)]
pub struct Listening {
    pub port: u16,
    pub proto: &'static str,
    pub bind: &'static str,
    pub addr: String,
    pub inode: u64,
}

fn bind_rank(bind: &str) -> u8 {
    match bind {
        "any" => 0,
        "ip" => 1,
        _ => 2,
    }
}

/// Hex local address from /proc/net (v4 little-endian words, v6 four of them) → bind kind.
/// `/proc/net` addresses are hex in host byte order per 32-bit word (little-endian on x86/arm).
fn parse_addr(hex: &str) -> Option<std::net::IpAddr> {
    let words: Vec<u32> = (0..hex.len() / 8).map(|i| u32::from_str_radix(&hex[i * 8..i * 8 + 8], 16).ok()).collect::<Option<_>>()?;
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    match bytes.len() {
        4 => Some(std::net::IpAddr::from(<[u8; 4]>::try_from(bytes).ok()?)),
        16 => {
            let v6 = std::net::Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?);
            Some(v6.to_ipv4_mapped().map(std::net::IpAddr::V4).unwrap_or(std::net::IpAddr::V6(v6)))
        }
        _ => None,
    }
}

fn bind_kind(hex: &str) -> &'static str {
    if hex.chars().all(|c| c == '0') {
        return "any";
    }
    match hex {
        "0100007F" | "00000000000000000000000001000000" => "local",
        h if h.len() == 8 && h.ends_with("7F") => "local",
        _ => "ip",
    }
}

/// `/proc/net/{tcp,udp}{,6}` → listening TCP sockets (state 0A) or bound, unconnected UDP
/// sockets (state 07 with no remote port).
/// TCP ports something listens on now (v4 or v6), without looking up their processes.
pub fn listening_tcp_ports() -> std::collections::HashSet<u16> {
    ["/proc/net/tcp", "/proc/net/tcp6"]
        .iter()
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .flat_map(|text| parse_listening(&text, "tcp").into_iter().map(|l| l.port).collect::<Vec<_>>())
        .collect()
}

pub fn parse_listening(text: &str, proto: &'static str) -> Vec<Listening> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            let state = *f.get(3)?;
            let listening = if proto == "tcp" { state == "0A" } else { state == "07" && f.get(2)?.ends_with(":0000") };
            if !listening {
                return None;
            }
            let (addr, port) = f.get(1)?.rsplit_once(':')?;
            let port = u16::from_str_radix(port, 16).ok()?;
            let inode = f.get(9)?.parse().ok()?;
            let text = parse_addr(addr).map(|ip| ip.to_string()).unwrap_or_default();
            (inode != 0).then_some(Listening { port, proto, bind: bind_kind(addr), addr: text, inode })
        })
        .collect()
}

/// Maps socket inodes to the pid holding them (only processes we may inspect).
fn socket_owners(inodes: &[u64]) -> HashMap<u64, u32> {
    let mut wanted: std::collections::HashSet<u64> = inodes.iter().copied().collect();
    let mut owners = HashMap::new();
    let Ok(entries) = std::fs::read_dir("/proc") else { return owners };
    for entry in entries.flatten() {
        if wanted.is_empty() {
            break;
        }
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else { continue };
        for fd in fds.flatten() {
            let Ok(target) = std::fs::read_link(fd.path()) else { continue };
            let target = target.to_string_lossy();
            let Some(inode) = target.strip_prefix("socket:[").and_then(|t| t.strip_suffix(']')).and_then(|t| t.parse::<u64>().ok()) else { continue };
            if wanted.remove(&inode) {
                owners.insert(inode, pid);
            }
        }
    }
    owners
}

/// True when the port answers an HTTP request on localhost.
fn probe_http(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, PROBE_TIMEOUT) else { return false };
    let _ = stream.set_read_timeout(Some(PROBE_TIMEOUT));
    let _ = stream.set_write_timeout(Some(PROBE_TIMEOUT));
    if stream.write_all(b"HEAD / HTTP/1.0\r\nHost: localhost\r\n\r\n").is_err() {
        return false;
    }
    let mut head = [0u8; 5];
    stream.read_exact(&mut head).is_ok() && &head == b"HTTP/"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cpu_and_memory() {
        let stat = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 50 0 25 400 25 0 0 0 0 0\ncpu1 50 0 25 400 25 0 0 0 0 0\nintr 1\n";
        assert_eq!(parse_cpu(stat), (1000, 850, 2));
        let mem = "MemTotal:       16000 kB\nMemFree:  1000 kB\nMemAvailable:   6000 kB\nSwapTotal: 2000 kB\nSwapFree: 1500 kB\n";
        assert_eq!(parse_meminfo(mem), (16000 * 1024, 10000 * 1024, 2000 * 1024, 500 * 1024));
    }

    #[test]
    fn parses_stat_with_odd_comm() {
        let text = "42 (tmux: server (x)) S 7 42 42 0 -1 4194560 1 0 0 0 30 12 0 0 20 0 1 0 5 100 200";
        let p = parse_stat(42, text, 9).unwrap();
        assert_eq!((p.comm.as_str(), p.ppid, p.ticks, p.rss_pages), ("tmux: server (x)", 7, 42, 9));
    }

    #[test]
    fn groups_children_under_the_app_below_a_launcher() {
        let procs = vec![
            ProcStat { pid: 1, ppid: 0, comm: "systemd".into(), ticks: 0, rss_pages: 1 },
            ProcStat { pid: 10, ppid: 1, comm: "cinnamon".into(), ticks: 0, rss_pages: 1 },
            ProcStat { pid: 11, ppid: 10, comm: "vivaldi-bin".into(), ticks: 0, rss_pages: 100 },
            ProcStat { pid: 12, ppid: 11, comm: "vivaldi-bin".into(), ticks: 0, rss_pages: 50 },
            ProcStat { pid: 20, ppid: 1, comm: "capyd".into(), ticks: 0, rss_pages: 1 },
            ProcStat { pid: 21, ppid: 20, comm: "zsh".into(), ticks: 0, rss_pages: 1 },
            ProcStat { pid: 22, ppid: 21, comm: "claude".into(), ticks: 0, rss_pages: 70 },
            ProcStat { pid: 23, ppid: 22, comm: "rg".into(), ticks: 0, rss_pages: 5 },
        ];
        let cpu = HashMap::from([(22, 30.0), (23, 10.0)]);
        let groups = group_processes(&procs, &cpu, 1);
        let vivaldi = groups.iter().find(|g| g.name == "Vivaldi").unwrap();
        assert_eq!((vivaldi.count, vivaldi.rss), (2, 150));
        let claude = groups.iter().find(|g| g.name == "Claude Code").unwrap();
        assert_eq!((claude.count, claude.cpu, claude.rss), (2, 40.0, 75));
        assert!(groups.iter().all(|g| g.name != "zsh" && g.name != "systemd"));
        assert_eq!(groups[0].name, "Vivaldi", "sorted by memory");
        assert_eq!(vivaldi.pids, vec![11, 12]);
    }

    #[test]
    fn reads_pss_from_smaps_rollup() {
        let text = "55d0-7ffd ---p 00000000 00:00 0 [rollup]\nRss:              213000 kB\nPss:              131072 kB\nPss_Anon:          55000 kB\n";
        assert_eq!(parse_pss(text), Some(128 * 1024 * 1024));
        assert_eq!(parse_pss("Rss: 1 kB\n"), None);
    }

    #[test]
    fn group_memory_uses_pss_of_this_process() {
        let me = std::process::id();
        let procs = vec![ProcStat { pid: me, ppid: 1, comm: "capy-test".into(), ticks: 0, rss_pages: 1 }];
        let mut groups = group_processes(&procs, &HashMap::new(), 1);
        Sampler::default().fill_pss(&mut groups, &procs, 1);
        assert!(groups[0].mem > 1, "PSS read from /proc for our own pid");
    }

    #[test]
    fn finds_listening_sockets() {
        let text = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 12345 1\n   1: 0100007F:1F91 0100007F:9C40 01 00000000:00000000 00:00000000 00000000  1000        0 999 1\n";
        assert_eq!(parse_listening(text, "tcp"), vec![Listening { port: 8080, proto: "tcp", bind: "local", addr: "127.0.0.1".into(), inode: 12345 }]);
        let udp = "  sl  local_address rem_address   st\n   0: 00000000:14E9 00000000:0000 07 00000000:00000000 00:00000000 00000000  1000        0 777 1\n";
        assert_eq!(parse_listening(udp, "udp"), vec![Listening { port: 5353, proto: "udp", bind: "any", addr: "0.0.0.0".into(), inode: 777 }]);
    }

    #[test]
    fn decodes_specific_bind_addresses() {
        let text = "  sl  local_address rem_address   st\n   0: 010011AC:0050 00000000:0000 0A 00000000:00000000 00:00000000 00000000  0        0 42 1\n";
        let found = parse_listening(text, "tcp");
        assert_eq!((found[0].bind, found[0].addr.as_str()), ("ip", "172.17.0.1"));
        assert_eq!(parse_addr("00000000000000000000000001000000").map(|ip| ip.to_string()).as_deref(), Some("::1"));
        assert_eq!(parse_addr("0000000000000000FFFF00000100007F").map(|ip| ip.to_string()).as_deref(), Some("127.0.0.1"));
    }
}
