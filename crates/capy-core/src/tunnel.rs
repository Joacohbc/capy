//! Remote access to `capy-web` through Tailscale or a named Cloudflare Tunnel (D47): what the
//! desktop detects, the argv it runs and how it reads those tools' output. Pure functions, so
//! the parsing of third-party output is covered without the tools installed.
//!
//! Every tunnel points at `127.0.0.1`; `tailscale funnel` and Cloudflare quick tunnels are never
//! built here, because they would publish the URL with nothing but the token in front of it.

use serde::Serialize;

/// Most tunnel names read from `cloudflared tunnel list`.
pub const MAX_TUNNELS: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TailscaleInfo {
    /// `tailscaled` is up and logged in (`BackendState == "Running"`).
    pub running: bool,
    /// MagicDNS name of this machine, without the trailing dot (`pc.tail1234.ts.net`).
    pub dns_name: Option<String>,
    /// Tailscale IPv4 of this machine (`100.64.0.0/10`).
    pub ipv4: Option<String>,
    /// The tailnet issues HTTPS certificates for this machine (`CertDomains`).
    pub https: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudflaredInfo {
    /// `cloudflared tunnel list` worked, so `cloudflared tunnel login` was done.
    pub logged_in: bool,
    pub tunnels: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessDetect {
    /// `None` when `tailscale` is not installed.
    pub tailscale: Option<TailscaleInfo>,
    /// `None` when `cloudflared` is not installed.
    pub cloudflared: Option<CloudflaredInfo>,
}

/// Reads `tailscale status --json`. Broken output reads as "not running".
pub fn parse_tailscale_status(json: &str) -> TailscaleInfo {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return TailscaleInfo::default() };
    let running = v["BackendState"].as_str() == Some("Running");
    let dns_name = v["Self"]["DNSName"].as_str().map(|s| s.trim_end_matches('.').to_ascii_lowercase()).filter(|s| validate_hostname(s).is_ok());
    let ipv4 = v["Self"]["TailscaleIPs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|ip| ip.as_str())
        .find(|ip| is_tailscale_ipv4(ip))
        .map(str::to_owned);
    let https = match (&dns_name, v["CertDomains"].as_array()) {
        (Some(name), Some(domains)) => domains.iter().filter_map(|d| d.as_str()).any(|d| d.trim_end_matches('.').eq_ignore_ascii_case(name)),
        _ => false,
    };
    TailscaleInfo { running, dns_name, ipv4, https }
}

/// Reads `cloudflared tunnel list -o json`: the names of the tunnels that are not deleted.
pub fn parse_tunnel_list(json: &str) -> Vec<String> {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    items
        .iter()
        .filter(|t| t["deleted_at"].as_str().is_none_or(|d| d.starts_with("0001-")))
        .filter_map(|t| t["name"].as_str())
        .filter(|n| validate_tunnel_name(n).is_ok())
        .take(MAX_TUNNELS)
        .map(str::to_owned)
        .collect()
}

/// `100.64.0.0/10`, the range Tailscale assigns from.
pub fn is_tailscale_ipv4(ip: &str) -> bool {
    match ip.parse::<std::net::Ipv4Addr>() {
        Ok(addr) => {
            let [a, b, ..] = addr.octets();
            a == 100 && (64..128).contains(&b)
        }
        Err(_) => false,
    }
}

/// A DNS name capy puts in an argv and a URL: lowercase labels `[a-z0-9-]`, at least two, no
/// scheme, port or path, and not an IP address.
pub fn validate_hostname(host: &str) -> Result<(), String> {
    let bad = || Err(format!("«{host}» no es un nombre de dominio válido (por ejemplo, capy.tudominio.com)"));
    if host.is_empty() || host.len() > 253 {
        return bad();
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return bad();
    }
    for label in &labels {
        let ok = !label.is_empty()
            && label.len() <= 63
            && label.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !label.starts_with('-')
            && !label.ends_with('-');
        if !ok {
            return bad();
        }
    }
    if labels.last().is_some_and(|tld| tld.bytes().all(|b| b.is_ascii_digit())) {
        return bad();
    }
    Ok(())
}

/// A Cloudflare tunnel name or UUID: `[A-Za-z0-9._-]`, never starting with `-` (it would read as
/// a flag of `cloudflared`).
pub fn validate_tunnel_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && !name.starts_with('.')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    if ok { Ok(()) } else { Err(format!("«{name}» no es un nombre de túnel válido (letras, números, «.», «_» o «-»)")) }
}

/// `tailscale serve` in the foreground (no `--bg`): HTTPS on the tailnet only, removed when the
/// process ends.
pub fn tailscale_serve_args(port: u16) -> Vec<String> {
    vec!["serve".into(), format!("--https={port}"), format!("http://127.0.0.1:{port}")]
}

/// The ingress capy gives `cloudflared`: capy-web only on `host`, 404 on every other hostname
/// routed to the same tunnel (older `route dns` records, a wildcard), which the Access check
/// never sees. Also overrides any ingress in the user's `~/.cloudflared/config.yml`.
pub fn cloudflared_config(host: &str, port: u16) -> Result<String, String> {
    validate_hostname(host)?;
    Ok(format!("ingress:\n  - hostname: {host}\n    service: http://127.0.0.1:{port}\n  - service: http_status:404\n"))
}

/// `cloudflared` running the user's named tunnel with the ingress file `config`. A short grace
/// period, so stopping it cuts the browsers connected through it.
pub fn cloudflared_run_args(config: &str, tunnel: &str) -> Result<Vec<String>, String> {
    validate_tunnel_name(tunnel)?;
    Ok(vec![
        "tunnel".into(),
        "--no-autoupdate".into(),
        "--grace-period".into(),
        "1s".into(),
        "--config".into(),
        config.into(),
        "run".into(),
        tunnel.into(),
    ])
}

/// Paths of capy-web the Access check asks for: the page and the WebSocket, so an Access app
/// that covers only part of the site is caught.
pub const ACCESS_PROBE_PATHS: [&str; 2] = ["/", "/ws"];

/// One request to `https://<host><path>` without credentials or redirects, printing the status and
/// where it redirects. `-q` first: the user's `~/.curlrc` (a `location`, a proxy) must not change
/// what is probed.
pub fn access_probe_args(host: &str, path: &str) -> Result<Vec<String>, String> {
    validate_hostname(host)?;
    if !ACCESS_PROBE_PATHS.contains(&path) {
        return Err(format!("ruta de comprobación desconocida: {path}"));
    }
    Ok([
        "-q", "-sS", "--noproxy", "*", "-o", "/dev/null", "--proto", "=https", "--max-time", "10", "-w", "%{http_code} %{redirect_url}",
    ]
    .iter()
    .map(|s| s.to_string())
    .chain(std::iter::once(format!("https://{host}{path}")))
    .collect())
}

/// What a line of `tailscale serve` says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServeLine {
    /// Serving at this URL.
    Ready(String),
    /// HTTPS / Serve is not enabled in the tailnet; the admin enables it at this URL.
    NeedsEnable(String),
    /// The user is not the tailscale operator.
    NeedsOperator,
    Other,
}

pub fn parse_serve_line(line: &str, dns_name: &str) -> ServeLine {
    let line = line.trim();
    let lower = line.to_ascii_lowercase();
    if lower.contains("access denied") || lower.contains("--operator") {
        return ServeLine::NeedsOperator;
    }
    if let Some(url) = line.split_whitespace().find(|w| w.starts_with("https://login.tailscale.com/")) {
        return ServeLine::NeedsEnable(url.to_owned());
    }
    let prefix = format!("https://{dns_name}");
    if !dns_name.is_empty() && line.starts_with(&prefix) && line[prefix.len()..].chars().next().is_none_or(|c| c == ':' || c == '/') {
        if let Some(url) = line.split_whitespace().next() {
            return ServeLine::Ready(url.to_owned());
        }
    }
    ServeLine::Other
}

/// What a line of `cloudflared tunnel run` says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloudflaredLine {
    /// The first connection to Cloudflare's edge is up.
    Ready,
    /// No `cert.pem` / credentials: `cloudflared tunnel login` is missing.
    NeedsLogin,
    /// The tunnel does not exist in the account.
    NotFound,
    Other,
}

pub fn parse_cloudflared_line(line: &str) -> CloudflaredLine {
    let lower = line.to_ascii_lowercase();
    if lower.contains("registered tunnel connection") {
        CloudflaredLine::Ready
    } else if lower.contains("cert.pem") || lower.contains("origin certificate") || lower.contains("tunnel login") {
        CloudflaredLine::NeedsLogin
    } else if lower.contains("not found") || lower.contains("no tunnel") || lower.contains("credentials file") && lower.contains("doesn't exist") {
        CloudflaredLine::NotFound
    } else {
        CloudflaredLine::Other
    }
}

/// What the public hostname answers to a request without Cloudflare Access credentials.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AccessCheck {
    /// Redirects to the Access login: only who the policy allows gets to capy-web.
    Protected,
    /// capy-web answers directly: only the token protects it.
    Open,
    /// Cloudflare answers but the hostname does not reach this tunnel (530 / error 1033).
    NotRouted,
    /// No answer (DNS not propagated, no network) or something unexpected.
    Unreachable,
}

/// A redirect to Cloudflare Access's login for `host`: on the team domain
/// (`<team>.cloudflareaccess.com`) or on `host` itself, path `/cdn-cgi/access/login`.
fn is_access_login(location: &str, host: &str) -> bool {
    let Some(rest) = location.strip_prefix("https://") else { return false };
    let (authority, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let login_host = authority.to_ascii_lowercase();
    let on_team = login_host.ends_with(".cloudflareaccess.com") && !login_host.contains(['@', ':']);
    let on_host = login_host == host;
    let path = path.split(['?', '#']).next().unwrap_or("");
    (on_team && (path == format!("/cdn-cgi/access/login/{host}") || path.starts_with(&format!("/cdn-cgi/access/login/{host}/"))))
        || (on_host && (path == "/cdn-cgi/access/login" || path.starts_with("/cdn-cgi/access/login/")))
}

/// Classifies `curl -w "%{http_code} %{redirect_url}"` for a request to `host`.
pub fn classify_access(output: &str, host: &str) -> AccessCheck {
    let mut parts = output.trim().splitn(2, ' ');
    let code: u16 = parts.next().and_then(|c| c.parse().ok()).unwrap_or(0);
    let location = parts.next().unwrap_or("").trim();
    match code {
        301 | 302 | 303 | 307 | 308 if is_access_login(location, host) => AccessCheck::Protected,
        200..=299 => AccessCheck::Open,
        530 | 1033 => AccessCheck::NotRouted,
        _ => AccessCheck::Unreachable,
    }
}

/// The token of capy-web's printed URL (`…/#token=<token>`).
pub fn token_of(url: &str) -> Option<&str> {
    url.split_once("#token=").map(|(_, t)| t).filter(|t| !t.is_empty())
}

/// `base` (`https://host[:port]/`) with the token in the fragment, as capy-web prints it.
pub fn remote_url(base: &str, token: &str) -> String {
    format!("{}/#token={token}", base.trim().trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = r#"{
      "BackendState": "Running",
      "Self": { "DNSName": "pc.tail1234.ts.net.", "TailscaleIPs": ["fd7a:115c:a1e0::1", "100.101.102.103"], "Online": true },
      "CertDomains": ["pc.tail1234.ts.net"]
    }"#;

    #[test]
    fn reads_a_running_tailscale_with_https() {
        let info = parse_tailscale_status(STATUS);
        assert_eq!(
            info,
            TailscaleInfo { running: true, dns_name: Some("pc.tail1234.ts.net".into()), ipv4: Some("100.101.102.103".into()), https: true }
        );
    }

    #[test]
    fn reads_tailscale_stopped_without_certs_or_broken() {
        let stopped = parse_tailscale_status(&STATUS.replace("\"Running\"", "\"Stopped\""));
        assert!(!stopped.running);
        let no_certs = parse_tailscale_status(&STATUS.replace("\"CertDomains\": [\"pc.tail1234.ts.net\"]", "\"CertDomains\": null"));
        assert!(no_certs.running && !no_certs.https);
        assert_eq!(parse_tailscale_status("not json"), TailscaleInfo::default());
        let odd_ip = parse_tailscale_status(&STATUS.replace("100.101.102.103", "192.168.1.2"));
        assert_eq!(odd_ip.ipv4, None);
    }

    #[test]
    fn tailscale_ipv4_is_the_cgnat_range_only() {
        assert!(is_tailscale_ipv4("100.64.0.1") && is_tailscale_ipv4("100.127.255.255"));
        assert!(!is_tailscale_ipv4("100.128.0.1") && !is_tailscale_ipv4("100.63.0.1") && !is_tailscale_ipv4("10.0.0.1") && !is_tailscale_ipv4("x"));
    }

    #[test]
    fn lists_live_tunnels_only() {
        let json = r#"[
          {"id":"a","name":"capy","deleted_at":"0001-01-01T00:00:00Z"},
          {"id":"b","name":"old","deleted_at":"2024-05-01T00:00:00Z"},
          {"id":"c","name":"-evil"},
          {"id":"d","name":"home.lab"}
        ]"#;
        assert_eq!(parse_tunnel_list(json), vec!["capy".to_string(), "home.lab".to_string()]);
        assert!(parse_tunnel_list("error").is_empty());
    }

    #[test]
    fn hostnames_are_plain_dns_names() {
        assert!(validate_hostname("capy.example.com").is_ok());
        assert!(validate_hostname("pc.tail1234.ts.net").is_ok());
        for bad in ["", "capy", "https://capy.example.com", "capy.example.com/x", "capy.example.com:443", "capy example.com", "a..b", "-a.com", "a-.com", "Capy.Example.com", "10.0.0.1", "capy.example.com\n"] {
            assert!(validate_hostname(bad).is_err(), "{bad:?}");
        }
        assert!(validate_hostname(&format!("{}.com", "a".repeat(64))).is_err());
        assert!(validate_hostname(&["abc"; 70].join(".")).is_err(), "over 253 bytes");
    }

    #[test]
    fn tunnel_names_never_read_as_flags() {
        assert!(validate_tunnel_name("capy").is_ok() && validate_tunnel_name("6ff42ae2-765d-4adf-8112-31c55c1551ef").is_ok());
        for bad in ["", "-h", "--config=/x", "a b", "a/b", ".x", &"a".repeat(65)] {
            assert!(validate_tunnel_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn tunnels_always_point_at_loopback_and_never_publish() {
        let serve = tailscale_serve_args(7474);
        assert_eq!(serve, vec!["serve", "--https=7474", "http://127.0.0.1:7474"]);
        let cf = cloudflared_run_args("/run/capy/cf.yml", "capy").unwrap();
        assert_eq!(cf, vec!["tunnel", "--no-autoupdate", "--grace-period", "1s", "--config", "/run/capy/cf.yml", "run", "capy"]);
        for argv in [&serve, &cf] {
            assert!(!argv.iter().any(|a| a.contains("funnel") || a.contains("--bg") || a.contains("trycloudflare") || a == "--url"));
        }
        assert!(cloudflared_run_args("/x", "--url").is_err());
        let probe = access_probe_args("capy.example.com", "/ws").unwrap();
        assert_eq!(probe[0], "-q", "curlrc is off only as the first argument");
        assert_eq!(probe.last().unwrap(), "https://capy.example.com/ws");
        assert!(probe.contains(&"=https".to_string()) && probe.contains(&"--noproxy".to_string()));
        assert!(!probe.iter().any(|a| a == "-L" || a == "--location"));
        assert!(access_probe_args("evil.com -o /tmp/x", "/").is_err());
        assert!(access_probe_args("capy.example.com", "/x").is_err());
    }

    #[test]
    fn reads_tailscale_serve_output() {
        let host = "pc.tail1234.ts.net";
        assert_eq!(parse_serve_line("https://pc.tail1234.ts.net:7474/", host), ServeLine::Ready("https://pc.tail1234.ts.net:7474/".into()));
        assert_eq!(parse_serve_line("|-- proxy http://127.0.0.1:7474", host), ServeLine::Other);
        assert_eq!(parse_serve_line("Available within your tailnet:", host), ServeLine::Other);
        assert_eq!(parse_serve_line("https://pc.tail1234.ts.net.evil.com/", host), ServeLine::Other);
        assert_eq!(
            parse_serve_line("         https://login.tailscale.com/f/serve?node=nABC", host),
            ServeLine::NeedsEnable("https://login.tailscale.com/f/serve?node=nABC".into())
        );
        assert_eq!(parse_serve_line("Access denied: serve config denied", host), ServeLine::NeedsOperator);
        assert_eq!(parse_serve_line("To not require root, use 'sudo tailscale set --operator=$USER' once.", host), ServeLine::NeedsOperator);
        assert_eq!(parse_serve_line("https://pc.tail1234.ts.net/", ""), ServeLine::Other);
    }

    #[test]
    fn reads_cloudflared_output() {
        assert_eq!(parse_cloudflared_line("2026-01-01T00:00:00Z INF Registered tunnel connection connIndex=0 location=eze01 protocol=quic"), CloudflaredLine::Ready);
        assert_eq!(parse_cloudflared_line("Cannot determine default origin certificate path. No file cert.pem in [~/.cloudflared]"), CloudflaredLine::NeedsLogin);
        assert_eq!(parse_cloudflared_line("2026-01-01 ERR error=\"tunnel capy not found\""), CloudflaredLine::NotFound);
        assert_eq!(parse_cloudflared_line("2026-01-01 INF Starting tunnel tunnelID=abc"), CloudflaredLine::Other);
    }

    #[test]
    fn the_ingress_serves_capy_web_on_the_checked_hostname_only() {
        assert_eq!(
            cloudflared_config("capy.example.com", 7474).unwrap(),
            "ingress:\n  - hostname: capy.example.com\n    service: http://127.0.0.1:7474\n  - service: http_status:404\n"
        );
        assert!(cloudflared_config("x.com\n  - service: http://127.0.0.1:22", 7474).is_err());
    }

    #[test]
    fn classifies_the_access_probe() {
        let host = "capy.example.com";
        assert_eq!(classify_access("302 https://team.cloudflareaccess.com/cdn-cgi/access/login/capy.example.com?kid=1", host), AccessCheck::Protected);
        assert_eq!(classify_access("302 https://capy.example.com/cdn-cgi/access/login?redirect_url=%2F", host), AccessCheck::Protected);
        assert_eq!(classify_access("302 https://elsewhere.example.com/", host), AccessCheck::Unreachable);
        assert_eq!(classify_access("200 ", host), AccessCheck::Open);
        assert_eq!(classify_access("530 ", host), AccessCheck::NotRouted);
        assert_eq!(classify_access("000 ", host), AccessCheck::Unreachable);
        assert_eq!(classify_access("", host), AccessCheck::Unreachable);
    }

    #[test]
    fn an_access_lookalike_is_not_protection() {
        let host = "capy.example.com";
        for fake in [
            "302 https://x.example.com/?a=/cdn-cgi/access/login",
            "302 https://evil.com/cdn-cgi/access/login/capy.example.com",
            "302 https://team.cloudflareaccess.com.evil.com/cdn-cgi/access/login/capy.example.com",
            "302 https://team.cloudflareaccess.com@evil.com/cdn-cgi/access/login/capy.example.com",
            "302 https://team.cloudflareaccess.com/cdn-cgi/access/login/other.example.com",
            "302 http://team.cloudflareaccess.com/cdn-cgi/access/login/capy.example.com",
            "302 https://capy.example.com/elsewhere?/cdn-cgi/access/login",
        ] {
            assert_ne!(classify_access(fake, host), AccessCheck::Protected, "{fake}");
        }
    }

    #[test]
    fn the_remote_url_keeps_capy_webs_token() {
        let local = "http://127.0.0.1:7474/#token=abc123";
        let token = token_of(local).unwrap();
        assert_eq!(remote_url("https://pc.tail1234.ts.net:7474/", token), "https://pc.tail1234.ts.net:7474/#token=abc123");
        assert_eq!(remote_url("https://capy.example.com", token), "https://capy.example.com/#token=abc123");
        assert_eq!(token_of("http://127.0.0.1:7474/"), None);
        assert_eq!(token_of("http://127.0.0.1:7474/#token="), None);
    }
}
