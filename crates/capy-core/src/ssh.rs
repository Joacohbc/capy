//! SSH target validation, `~/.ssh/config` discovery, ControlMaster command construction and
//! remote host probe parsing. Kept Tauri-free so all security invariants are unit-tested.

use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::env::scrub_agent_markers;

pub const MAX_TARGET_LEN: usize = 256;
pub const MAX_INCLUDE_DEPTH: usize = 4;
pub const MAX_CONFIG_FILES: usize = 64;
pub const CONNECT_TIMEOUT_SECS: u32 = 10;
pub const SERVER_ALIVE_INTERVAL_SECS: u32 = 15;
pub const SERVER_ALIVE_COUNT_MAX: u32 = 3;

/// Fixed remote probe command (zero user interpolation) run over SSH in a single round-trip.
pub const PROBE_SCRIPT: &str = concat!(
    "printf 'OS=%s\\nARCH=%s\\nHOME=%s\\n' \"$(uname -s)\" \"$(uname -m)\" \"$HOME\"; ",
    "BIN=\"\"; ",
    "if [ -x \"$HOME/.local/bin/capyd\" ]; then BIN=\"$HOME/.local/bin/capyd\"; ",
    "elif command -v capyd >/dev/null 2>&1; then BIN=\"$(command -v capyd)\"; fi; ",
    "printf 'BIN=%s\\n' \"$BIN\"; ",
    "if [ -n \"$BIN\" ]; then ",
    "printf 'PROTO=%s\\n' \"$(\"$BIN\" --protocol-version 2>/dev/null || true)\"; ",
    "printf 'WRPC=%s\\n' \"$(\"$BIN\" --workspace-rpc-version 2>/dev/null || true)\"; ",
    "fi"
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshTarget {
    pub raw: String,
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
}

impl SshTarget {
    /// Destination argument passed after `--` to `ssh` (`user@host` or `host`).
    pub fn destination(&self) -> String {
        match &self.user {
            Some(user) => format!("{user}@{}", self.host),
            None => self.host.clone(),
        }
    }

    /// Canonical string stored in `Space.host` and used as pool key.
    pub fn canonical(&self) -> String {
        let host = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
        match (&self.user, self.port) {
            (Some(u), Some(p)) => format!("{u}@{host}:{p}"),
            (Some(u), None) => format!("{u}@{host}"),
            (None, Some(p)) => format!("{host}:{p}"),
            (None, None) => host,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshConfigHost {
    pub alias: String,
    pub hostname: Option<String>,
    pub user: Option<String>,
    pub port: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteProbe {
    pub os: String,
    pub arch: String,
    pub home: String,
    pub capyd_path: Option<String>,
    pub protocol_version: Option<u32>,
    pub workspace_rpc_version: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SshFailureKind {
    AuthFailed,
    HostKeyFailed,
    Unreachable,
    Other,
}

fn has_forbidden_chars(s: &str) -> bool {
    s.chars().any(|c| {
        c.is_control()
            || c.is_whitespace()
            || matches!(c, ';' | '&' | '|' | '$' | '`' | '\'' | '"' | '\\' | '<' | '>' | '(' | ')' | '*' | '?' | '{' | '}')
    })
}

/// Validates and parses an SSH destination (`alias`, `user@host`, `host:port`, `user@[::1]:2222`).
/// Strictly rejects leading `-` and shell/control characters to prevent option injection.
pub fn parse_target(input: &str) -> Result<SshTarget, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("destino SSH vacío".into());
    }
    if trimmed.len() > MAX_TARGET_LEN {
        return Err("destino SSH demasiado largo".into());
    }
    if trimmed.starts_with('-') {
        return Err("el destino SSH no puede comenzar con '-'".into());
    }
    if has_forbidden_chars(trimmed) {
        return Err("el destino SSH contiene caracteres no permitidos".into());
    }

    let (user, rest) = match trimmed.rsplit_once('@') {
        Some((u, h)) => {
            if u.is_empty() || u.starts_with('-') || u.contains('@') || u.contains(':') || u.contains('/') {
                return Err("usuario SSH inválido".into());
            }
            (Some(u.to_owned()), h)
        }
        None => (None, trimmed),
    };

    if rest.is_empty() || rest.starts_with('-') {
        return Err("host SSH inválido".into());
    }

    let (host, port) = if let Some(after_open) = rest.strip_prefix('[') {
        let Some((addr, tail)) = after_open.split_once(']') else {
            return Err("dirección IPv6 sin cierre ']'".into());
        };
        if addr.is_empty() || addr.starts_with('-') {
            return Err("dirección IPv6 inválida".into());
        }
        let port = if tail.is_empty() {
            None
        } else if let Some(port_str) = tail.strip_prefix(':') {
            Some(parse_port(port_str)?)
        } else {
            return Err("puerto SSH inválido".into());
        };
        (addr.to_owned(), port)
    } else if let Some((h, p)) = rest.rsplit_once(':') {
        if h.contains(':') {
            return Err("usa corchetes [ipv6] para direcciones IPv6".into());
        }
        if h.is_empty() || h.starts_with('-') {
            return Err("host SSH inválido".into());
        }
        (h.to_owned(), Some(parse_port(p)?))
    } else {
        (rest.to_owned(), None)
    };

    if host.contains('/') {
        return Err("el host SSH no puede contener '/'".into());
    }

    Ok(SshTarget { raw: trimmed.to_owned(), user, host, port })
}

fn parse_port(s: &str) -> Result<u16, String> {
    let port: u16 = s.parse().map_err(|_| "puerto SSH inválido".to_owned())?;
    if port == 0 {
        return Err("el puerto SSH debe ser mayor que 0".into());
    }
    Ok(port)
}

/// Directory for capy-owned OpenSSH ControlMaster sockets (`0700`).
pub fn control_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(|d| PathBuf::from(d).join("capy"))
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/capy-{}", current_uid())));
    base.join("ssh")
}

pub fn ensure_control_dir(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
}

fn current_uid() -> u32 {
    fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap_or(0)
}

/// Pure `argv` list for OpenSSH with private ControlMaster multiplexing and `--` separator.
pub fn ssh_base_args(target: &SshTarget, control_dir: &Path) -> Vec<String> {
    let mut args = vec![
        "-T".into(),
        "-o".into(),
        "ControlMaster=auto".into(),
        "-o".into(),
        format!("ControlPath={}/ctl-%C", control_dir.to_string_lossy()),
        "-o".into(),
        "ControlPersist=60".into(),
        "-o".into(),
        format!("ServerAliveInterval={SERVER_ALIVE_INTERVAL_SECS}"),
        "-o".into(),
        format!("ServerAliveCountMax={SERVER_ALIVE_COUNT_MAX}"),
        "-o".into(),
        format!("ConnectTimeout={CONNECT_TIMEOUT_SECS}"),
        "-o".into(),
        "IPQoS=lowdelay".into(),
    ];
    if let Some(port) = target.port {
        args.push("-p".into());
        args.push(port.to_string());
    }
    args.push("--".into());
    args.push(target.destination());
    args
}

/// Quotes one remote argument for the login shell. OpenSSH joins remote arguments with spaces
/// and hands the string to the remote shell, so a path such as `/home/a b/.local/bin/capyd`
/// would otherwise split. Plain words are left as they are to keep `ps` output readable.
pub fn quote_remote_arg(arg: &str) -> String {
    let plain = !arg.is_empty()
        && arg.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '@' | '%' | '+' | '=' | ':' | ',' | '.' | '/' | '-'));
    if plain {
        return arg.to_owned();
    }
    format!("'{}'", arg.replace('\'', "'\\''"))
}

/// Remote install location of `capyd` for a probed `$HOME`.
pub fn remote_capyd_path(home: &str) -> String {
    format!("{}/.local/bin/capyd", home.trim_end_matches('/'))
}

/// Whether the remote `capyd` is missing or speaks another protocol than this build.
pub fn needs_install(probe: &RemoteProbe, protocol: u32, workspace_rpc: u32) -> bool {
    probe.capyd_path.is_none() || probe.protocol_version != Some(protocol) || probe.workspace_rpc_version != Some(workspace_rpc)
}

/// Checks a probe taken right after installing: a stale cached binary would otherwise be
/// "installed" on every connect and then rejected by the handshake.
pub fn verify_installed(probe: &RemoteProbe, protocol: u32, workspace_rpc: u32) -> Result<(), String> {
    if !needs_install(probe, protocol, workspace_rpc) {
        return Ok(());
    }
    let shown = |v: Option<u32>| v.map_or_else(|| "?".to_owned(), |v| v.to_string());
    Err(format!(
        "el capyd instalado no coincide con esta versión de capy (protocolo {}/{protocol}, workspace {}/{workspace_rpc}); \
         borra el binario en caché de ~/.cache/capy/remote-bin o recompílalo",
        shown(probe.protocol_version),
        shown(probe.workspace_rpc_version),
    ))
}

/// Builds an `ssh` `Command` using `argv` only, scrubbing inherited agent markers and wiring
/// `capy --askpass` when provided.
pub fn build_ssh_command(
    target: &SshTarget,
    control_dir: &Path,
    remote_cmd: &[&str],
    askpass: Option<(&Path, &str)>,
) -> Command {
    let mut cmd = Command::new("ssh");
    scrub_agent_markers(&mut cmd);
    cmd.args(ssh_base_args(target, control_dir));
    for arg in remote_cmd {
        cmd.arg(quote_remote_arg(arg));
    }
    if let Some((exe, token)) = askpass {
        cmd.env("SSH_ASKPASS", exe);
        cmd.env("SSH_ASKPASS_REQUIRE", "force");
        cmd.env("CAPY_ASKPASS", "1");
        cmd.env("CAPY_ASKPASS_TOKEN", token);
        if std::env::var_os("DISPLAY").is_none() {
            cmd.env("DISPLAY", ":0");
        }
    }
    cmd
}

/// Parses the fixed `PROBE_SCRIPT` output into structured remote host metadata.
pub fn parse_probe_output(stdout: &str) -> Result<RemoteProbe, String> {
    let mut os = None;
    let mut arch = None;
    let mut home = None;
    let mut capyd_path = None;
    let mut protocol_version = None;
    let mut workspace_rpc_version = None;

    for line in stdout.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        match k {
            "OS" if !v.is_empty() => os = Some(v.to_owned()),
            "ARCH" if !v.is_empty() => arch = Some(v.to_owned()),
            "HOME" if !v.is_empty() => home = Some(v.to_owned()),
            "BIN" if !v.is_empty() => capyd_path = Some(v.to_owned()),
            "PROTO" if !v.is_empty() => protocol_version = v.parse::<u32>().ok(),
            "WRPC" if !v.is_empty() => workspace_rpc_version = v.parse::<u32>().ok(),
            _ => {}
        }
    }

    let os = os.ok_or_else(|| "no se pudo detectar el sistema operativo remoto".to_owned())?;
    if os != "Linux" {
        return Err(format!("el servidor remoto usa {os}; capyd solo soporta Linux"));
    }
    let arch = arch.ok_or_else(|| "no se pudo detectar la arquitectura remota".to_owned())?;
    let home = home.unwrap_or_else(|| "/".into());

    Ok(RemoteProbe { os, arch, home, capyd_path, protocol_version, workspace_rpc_version })
}

/// Classifies `ssh` stderr so auth/host-key failures do not trigger reconnect loops (`fail2ban`).
pub fn classify_ssh_failure(stderr: &str) -> SshFailureKind {
    let lower = stderr.to_lowercase();
    if lower.contains("host key verification failed")
        || lower.contains("remote host identification has changed")
        || lower.contains("offending")
    {
        return SshFailureKind::HostKeyFailed;
    }
    if lower.contains("permission denied")
        || lower.contains("too many authentication failures")
        || lower.contains("authentication failed")
        || lower.contains("passphrase")
    {
        return SshFailureKind::AuthFailed;
    }
    if lower.contains("could not resolve hostname")
        || lower.contains("connection refused")
        || lower.contains("connection timed out")
        || lower.contains("no route to host")
        || lower.contains("network is unreachable")
    {
        return SshFailureKind::Unreachable;
    }
    SshFailureKind::Other
}

/// Reads concrete `Host` entries from `~/.ssh/config` (and `Include`d files), skipping wildcards.
pub fn parse_ssh_config(path: &Path) -> Vec<SshConfigHost> {
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut visited = HashSet::new();
    let mut hosts = Vec::new();
    let mut seen_aliases = HashSet::new();
    parse_config_file(path, base_dir, 0, &mut visited, &mut seen_aliases, &mut hosts);
    hosts
}

fn parse_config_file(
    path: &Path,
    base_dir: &Path,
    depth: usize,
    visited: &mut HashSet<PathBuf>,
    seen_aliases: &mut HashSet<String>,
    out: &mut Vec<SshConfigHost>,
) {
    if depth > MAX_INCLUDE_DEPTH || visited.len() >= MAX_CONFIG_FILES {
        return;
    }
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if !visited.insert(canonical) {
        return;
    }
    let Ok(text) = fs::read_to_string(path) else { return };
    let mut active_indices: Vec<usize> = Vec::new();

    for raw_line in text.lines() {
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        let Some((keyword, value)) = split_directive(line) else { continue };
        match keyword.to_ascii_lowercase().as_str() {
            "include" => {
                for pattern in value.split_whitespace() {
                    for inc in expand_include(pattern, base_dir) {
                        parse_config_file(&inc, base_dir, depth + 1, visited, seen_aliases, out);
                    }
                }
            }
            "host" => {
                active_indices.clear();
                for token in value.split_whitespace() {
                    if token.contains('*') || token.contains('?') || token.starts_with('!') || token.starts_with('-') {
                        continue;
                    }
                    if seen_aliases.insert(token.to_owned()) {
                        let idx = out.len();
                        out.push(SshConfigHost {
                            alias: token.to_owned(),
                            hostname: None,
                            user: None,
                            port: None,
                        });
                        active_indices.push(idx);
                    }
                }
            }
            "hostname" => {
                let val = unquote(value);
                for &idx in &active_indices {
                    if out[idx].hostname.is_none() {
                        out[idx].hostname = Some(val.to_owned());
                    }
                }
            }
            "user" => {
                let val = unquote(value);
                for &idx in &active_indices {
                    if out[idx].user.is_none() {
                        out[idx].user = Some(val.to_owned());
                    }
                }
            }
            "port" => {
                if let Ok(port) = unquote(value).parse::<u16>() {
                    if port > 0 {
                        for &idx in &active_indices {
                            if out[idx].port.is_none() {
                                out[idx].port = Some(port);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn strip_comment(line: &str) -> &str {
    let mut in_quotes = false;
    for (i, ch) in line.char_indices() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == '#' && !in_quotes {
            return &line[..i];
        }
    }
    line
}

fn split_directive(line: &str) -> Option<(&str, &str)> {
    let idx = line.find(|c: char| c.is_whitespace() || c == '=')?;
    let key = &line[..idx];
    let rest = line[idx..].trim_start_matches(|c: char| c.is_whitespace() || c == '=');
    if key.is_empty() || rest.is_empty() {
        return None;
    }
    Some((key, rest))
}

fn unquote(s: &str) -> &str {
    let trimmed = s.trim();
    trimmed.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(trimmed)
}

fn expand_include(pattern: &str, base_dir: &Path) -> Vec<PathBuf> {
    let expanded = if let Some(rest) = pattern.strip_prefix("~/") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(rest)).unwrap_or_else(|| PathBuf::from(pattern))
    } else {
        let p = Path::new(pattern);
        if p.is_absolute() { p.to_path_buf() } else { base_dir.join(p) }
    };

    let Some(file_name) = expanded.file_name().and_then(|n| n.to_str()) else { return Vec::new() };
    if !file_name.contains('*') && !file_name.contains('?') {
        return if expanded.is_file() { vec![expanded] } else { Vec::new() };
    }
    let Some(parent) = expanded.parent() else { return Vec::new() };
    let Ok(entries) = fs::read_dir(parent) else { return Vec::new() };
    let mut matched: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| glob_match(file_name, n)))
        .collect();
    matched.sort();
    matched
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut pi, mut ti, mut star, mut match_ti) = (0usize, 0usize, None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            match_ti = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            match_ti += 1;
            ti = match_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_targets_and_rejects_option_injection() {
        assert_eq!(
            parse_target("prod").unwrap(),
            SshTarget { raw: "prod".into(), user: None, host: "prod".into(), port: None }
        );
        assert_eq!(
            parse_target("ubuntu@10.0.0.5:2222").unwrap(),
            SshTarget { raw: "ubuntu@10.0.0.5:2222".into(), user: Some("ubuntu".into()), host: "10.0.0.5".into(), port: Some(2222) }
        );
        assert_eq!(
            parse_target("dev@[::1]:22").unwrap().canonical(),
            "dev@[::1]:22"
        );

        for bad in [
            "",
            "   ",
            "-oProxyCommand=sh",
            "-V",
            "user@-host",
            "host with spaces",
            "host;id",
            "host\nid",
            "host:0",
            "host:99999",
            "a/b",
            &"a".repeat(MAX_TARGET_LEN + 1),
        ] {
            assert!(parse_target(bad).is_err(), "expected error for {bad:?}");
        }
    }

    #[test]
    fn ssh_base_args_always_places_double_dash_before_destination() {
        let target = parse_target("alice@box:2200").unwrap();
        let args = ssh_base_args(&target, Path::new("/run/user/1000/capy/ssh"));
        let sep = args.iter().position(|a| a == "--").expect("-- separator");
        assert_eq!(args[sep + 1], "alice@box");
        assert!(args.windows(2).any(|w| w == ["-p", "2200"]));
        assert!(args.iter().any(|a| a == "ControlMaster=auto"));
    }

    #[test]
    fn parses_ssh_config_with_includes_and_skips_wildcards() {
        let dir = std::env::temp_dir().join(format!("capy-ssh-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("conf.d")).unwrap();
        fs::write(
            dir.join("config"),
            "Include conf.d/*.conf\nHost *\n  User ignored\nHost prod staging\n  HostName 10.0.0.1\n  User deploy\n  Port 2222\n",
        )
        .unwrap();
        fs::write(
            dir.join("conf.d/dev.conf"),
            "# comment\nInclude ../config\nHost devbox\n  HostName=192.168.1.9\n  User \"alice\"\n",
        )
        .unwrap();

        let hosts = parse_ssh_config(&dir.join("config"));
        let aliases: Vec<&str> = hosts.iter().map(|h| h.alias.as_str()).collect();
        assert_eq!(aliases, vec!["devbox", "prod", "staging"]);
        assert_eq!(hosts[0].hostname.as_deref(), Some("192.168.1.9"));
        assert_eq!(hosts[0].user.as_deref(), Some("alice"));
        assert_eq!(hosts[1].port, Some(2222));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_probe_output_and_rejects_non_linux() {
        let probe = parse_probe_output("OS=Linux\nARCH=aarch64\nHOME=/home/ubuntu\nBIN=/home/ubuntu/.local/bin/capyd\nPROTO=4\nWRPC=1\n").unwrap();
        assert_eq!(probe.arch, "aarch64");
        assert_eq!(probe.protocol_version, Some(4));
        assert_eq!(probe.workspace_rpc_version, Some(1));

        let mac = parse_probe_output("OS=Darwin\nARCH=arm64\nHOME=/Users/a\n");
        assert!(mac.is_err());
    }

    #[test]
    fn classifies_auth_and_host_key_errors_for_fail2ban_guard() {
        assert_eq!(classify_ssh_failure("Permission denied (publickey,password)."), SshFailureKind::AuthFailed);
        assert_eq!(classify_ssh_failure("Host key verification failed."), SshFailureKind::HostKeyFailed);
        assert_eq!(classify_ssh_failure("ssh: connect to host x port 22: Connection timed out"), SshFailureKind::Unreachable);
    }

    #[test]
    fn remote_args_survive_openssh_space_joining() {
        let args = ["printf", "%s|", "/home/a b/.local/bin/capyd", "it's", "--stdio", ""];
        // What OpenSSH does on the server: join with spaces and run through the login shell.
        let joined = args.iter().map(|a| quote_remote_arg(a)).collect::<Vec<_>>().join(" ");
        let out = Command::new("sh").arg("-c").arg(&joined).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "/home/a b/.local/bin/capyd|it's|--stdio||");
        assert_eq!(quote_remote_arg("--workspace-stdio"), "--workspace-stdio");
        assert_eq!(quote_remote_arg("/home/u/.local/bin/capyd"), "/home/u/.local/bin/capyd");
    }

    fn probe_with(proto: Option<u32>, wrpc: Option<u32>) -> RemoteProbe {
        RemoteProbe {
            os: "Linux".into(),
            arch: "aarch64".into(),
            home: "/home/pi/".into(),
            capyd_path: Some("/home/pi/.local/bin/capyd".into()),
            protocol_version: proto,
            workspace_rpc_version: wrpc,
        }
    }

    #[test]
    fn install_is_verified_against_this_build() {
        assert!(!needs_install(&probe_with(Some(4), Some(2)), 4, 2));
        assert!(needs_install(&probe_with(Some(4), Some(1)), 4, 2));
        assert!(needs_install(&RemoteProbe { capyd_path: None, ..probe_with(Some(4), Some(2)) }, 4, 2));

        assert!(verify_installed(&probe_with(Some(4), Some(2)), 4, 2).is_ok());
        let stale = verify_installed(&probe_with(Some(4), Some(1)), 4, 2).unwrap_err();
        assert!(stale.contains("workspace 1/2"), "{stale}");
        assert_eq!(remote_capyd_path("/home/pi/"), "/home/pi/.local/bin/capyd");
    }

    #[test]
    fn probe_script_executes_cleanly_over_sh_stdin() {
        use std::io::Write;
        use std::process::Stdio;
        let mut child = Command::new("sh")
            .arg("-s")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(PROBE_SCRIPT.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
        let probe = parse_probe_output(&String::from_utf8_lossy(&out.stdout)).unwrap();
        assert_eq!(probe.os, "Linux");
        assert!(!probe.arch.is_empty());
        assert!(!probe.home.is_empty());
    }
}
