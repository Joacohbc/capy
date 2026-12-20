//! Remote access to `capy-web` through Tailscale or Cloudflare Tunnel (D47): what the desktop
//! detects, the argv it runs and how it reads those tools' output. Pure functions, so the
//! parsing of third-party output is covered without the tools installed.
//!
//! Every tunnel points at `127.0.0.1`. `tailscale funnel` is never built here. A quick tunnel
//! carries `--allowed-mail` (`cloudflared` itself asks for an emailed one-time PIN and refuses to
//! start rather than fall back to public) unless the user confirmed, in red, a public one that
//! only the token protects: `mails` is then `None`, never an empty list.

use serde::{Deserialize, Serialize};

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
    /// Zones the login's API token can use (`capy.<zone>` is offered as the hostname).
    pub zones: Vec<String>,
    /// This `cloudflared` can protect a quick tunnel by email (`--allowed-mail`, 2026.9.2+).
    pub quick_protect: bool,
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

/// First `cloudflared` release with `--allowed-mail` (protected quick tunnels).
const QUICK_PROTECT_SINCE: (u32, u32, u32) = (2026, 9, 2);

/// Reads `cloudflared --version` (`cloudflared version 2026.12.2 (built …)`): whether it has
/// `--allowed-mail`. A version it cannot read does not.
pub fn supports_allowed_mail(version_output: &str) -> bool {
    let Some(version) = version_output.split_whitespace().skip_while(|w| *w != "version").nth(1) else { return false };
    let mut parts = version.split('.').map(|p| p.parse::<u32>());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(Ok(y)), Some(Ok(m)), Some(Ok(p))) => (y, m, p) >= QUICK_PROTECT_SINCE,
        _ => false,
    }
}

/// Most entries of `--allowed-mail` capy passes.
pub const MAX_ALLOWED_MAIL: usize = 20;

/// The `--allowed-mail` list typed by the user: addresses (`alice@example.com`) or whole domains
/// (`*@example.com`), separated by commas or spaces. Never empty: an empty list would be a
/// public tunnel.
pub fn parse_allowed_mail(raw: &str) -> Result<Vec<String>, String> {
    let entries: Vec<String> = raw.split([',', ' ', '\n', '\t']).map(str::trim).filter(|e| !e.is_empty()).map(str::to_ascii_lowercase).collect();
    if entries.is_empty() {
        return Err("indica al menos un correo o *@dominio que pueda entrar".into());
    }
    if entries.len() > MAX_ALLOWED_MAIL {
        return Err(format!("como mucho {MAX_ALLOWED_MAIL} correos o dominios"));
    }
    for entry in &entries {
        let ok = entry.split_once('@').is_some_and(|(local, domain)| {
            let local_ok = local == "*"
                || (!local.is_empty() && local.len() <= 64 && !local.starts_with(['-', '.']) && local.bytes().all(|b| b.is_ascii_alphanumeric() || b"._%+-".contains(&b)));
            local_ok && validate_hostname(domain).is_ok()
        });
        if !ok {
            return Err(format!("«{entry}» no es un correo ni un *@dominio válido"));
        }
    }
    Ok(entries)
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
pub fn tailscale_serve_args(port: u16, v6: bool) -> Vec<String> {
    vec!["serve".into(), format!("--https={port}"), loopback_origin(port, v6)]
}

/// Where a forwarded local server answers: `127.0.0.1`, or IPv6 loopback when it listens only
/// there (`localhost` resolving to `::1`, as Vite does on recent Node). capy-web is always v4.
pub fn loopback_origin(port: u16, v6: bool) -> String {
    if v6 {
        format!("http://[::1]:{port}")
    } else {
        format!("http://127.0.0.1:{port}")
    }
}

/// Removes the `tailscale serve` config for `port` when the foreground process could not do it
/// itself (it had to be killed).
pub fn tailscale_serve_off_args(port: u16) -> Vec<String> {
    vec!["serve".into(), format!("--https={port}"), "off".into()]
}

/// The ingress capy gives `cloudflared`: capy-web only on `host`, 404 on every other hostname
/// routed to the same tunnel (older `route dns` records, a wildcard), which the Access check
/// never sees. Also overrides any ingress in the user's `~/.cloudflared/config.yml`.
pub fn cloudflared_config(host: &str, port: u16) -> Result<String, String> {
    cloudflared_ingress(&[(host.to_owned(), port, false)])
}

/// The tunnel that serves exposed dev ports, apart from capy-web's: two connectors of one
/// tunnel would share its traffic, each answering 404 for the other's hostnames.
pub const PORTS_TUNNEL: &str = "capy-ports";

/// Ingress with one rule per `(hostname, port, v6)` on loopback, then 404 for anything else.
pub fn cloudflared_ingress(routes: &[(String, u16, bool)]) -> Result<String, String> {
    if routes.is_empty() {
        return Err("el túnel no tiene nada que servir".into());
    }
    let mut out = String::from("ingress:\n");
    for (i, (host, port, v6)) in routes.iter().enumerate() {
        validate_hostname(host)?;
        if *port == 0 {
            return Err("puerto no válido: 0".into());
        }
        if routes[..i].iter().any(|(h, _, _)| h.eq_ignore_ascii_case(host)) {
            return Err(format!("{host} aparece dos veces"));
        }
        out.push_str(&format!("  - hostname: {host}\n    service: {}\n", loopback_origin(*port, *v6)));
    }
    out.push_str("  - service: http_status:404\n");
    Ok(out)
}

/// The credentials `cloudflared tunnel login` leaves in `cert.pem`: an API token for the zone the
/// user picked. Never serialized and never printed (`Debug` hides the token).
#[derive(Clone, PartialEq, Eq)]
pub struct CertToken {
    pub zone_id: String,
    pub account_id: String,
    pub api_token: String,
}

impl std::fmt::Debug for CertToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CertToken").field("zone_id", &self.zone_id).field("account_id", &self.account_id).field("api_token", &"***").finish()
    }
}

/// Standard base64 (with or without padding); None on any other character.
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace()) {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Reads the `ARGO TUNNEL TOKEN` block of `cert.pem`.
pub fn parse_cert_pem(pem: &str) -> Option<CertToken> {
    let start = pem.find("-----BEGIN ARGO TUNNEL TOKEN-----")? + "-----BEGIN ARGO TUNNEL TOKEN-----".len();
    let end = start + pem[start..].find("-----END ARGO TUNNEL TOKEN-----")?;
    let v: serde_json::Value = serde_json::from_slice(&base64_decode(&pem[start..end])?).ok()?;
    let field = |k: &str| v[k].as_str().filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic())).map(str::to_owned);
    Some(CertToken { zone_id: field("zoneID")?, account_id: field("accountID").unwrap_or_default(), api_token: field("apiToken")? })
}

/// What capy keeps of the Cloudflare mode, in the system keyring (not `settings.json`): the
/// named tunnel and its hostname, and the emails of the quick tunnel. Invalid fields are dropped.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CloudflareConfig {
    pub tunnel: Option<String>,
    pub hostname: Option<String>,
    pub allowed_mail: Option<String>,
    /// With cloudflared logged in, the user picked the quick tunnel over their own domain.
    pub quick: bool,
}

impl CloudflareConfig {
    pub fn validated(self) -> Self {
        Self {
            tunnel: self.tunnel.filter(|t| validate_tunnel_name(t).is_ok()),
            hostname: self.hostname.filter(|h| validate_hostname(h).is_ok()),
            allowed_mail: self.allowed_mail.filter(|m| parse_allowed_mail(m).is_ok()),
            quick: self.quick,
        }
    }

    /// Reads what the keyring holds; anything unreadable is an empty config.
    pub fn from_json(json: &str) -> Self {
        serde_json::from_str::<Self>(json).unwrap_or_default().validated()
    }
}

/// Most zones offered for the hostname.
pub const MAX_ZONES: usize = 50;

/// Active zone names of a Cloudflare API answer (`/zones` lists them, `/zones/<id>` is one).
pub fn parse_zones(json: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    if v["success"].as_bool() != Some(true) {
        return Vec::new();
    }
    let items: Vec<&serde_json::Value> = match &v["result"] {
        serde_json::Value::Array(list) => list.iter().collect(),
        one @ serde_json::Value::Object(_) => vec![one],
        _ => Vec::new(),
    };
    items
        .into_iter()
        .filter(|z| z["status"].as_str() == Some("active"))
        .filter_map(|z| z["name"].as_str().map(str::to_ascii_lowercase))
        .filter(|n| validate_hostname(n).is_ok())
        .take(MAX_ZONES)
        .collect()
}

/// `curl` arguments for a GET to the Cloudflare API: the `Authorization` header is read from
/// stdin (`-H @-`), so the token never shows in the process list.
pub fn cloudflare_api_args(path: &str) -> Result<Vec<String>, String> {
    let ok = path.starts_with('/') && path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/?=&_-".contains(&b));
    if !ok {
        return Err(format!("ruta de la API no válida: {path}"));
    }
    Ok(["-q", "-sS", "--noproxy", "*", "--proto", "=https", "--max-time", "10", "-H", "@-"]
        .iter()
        .map(|s| s.to_string())
        .chain(std::iter::once(format!("https://api.cloudflare.com/client/v4{path}")))
        .collect())
}

/// `host` is a name under one of `zones` (never the zone itself): `cloudflared tunnel route dns`
/// would otherwise append the zone (`capy.example.com` → `capy.example.com.<zone>`).
pub fn zone_of<'a>(host: &str, zones: &'a [String]) -> Option<&'a str> {
    zones.iter().map(String::as_str).filter(|z| host.len() > z.len() + 1 && host.ends_with(z) && host.as_bytes()[host.len() - z.len() - 1] == b'.').max_by_key(|z| z.len())
}

pub fn cloudflared_create_args(tunnel: &str) -> Result<Vec<String>, String> {
    validate_tunnel_name(tunnel)?;
    Ok(vec!["tunnel".into(), "create".into(), tunnel.into()])
}

/// Points `host` at the tunnel. Never `--overwrite-dns`: an existing record of the user is
/// reported, not replaced.
pub fn cloudflared_route_args(tunnel: &str, host: &str) -> Result<Vec<String>, String> {
    validate_tunnel_name(tunnel)?;
    validate_hostname(host)?;
    Ok(vec!["tunnel".into(), "route".into(), "dns".into(), tunnel.into(), host.into()])
}

/// Reads `cloudflared tunnel route dns` output: the record must be exactly `host`.
pub fn check_route_output(output: &str, host: &str) -> Result<(), String> {
    for line in output.lines() {
        if let Some(rest) = line.split("Added CNAME ").nth(1) {
            let name = rest.split_whitespace().next().unwrap_or("");
            return if name.eq_ignore_ascii_case(host) {
                Ok(())
            } else {
                Err(format!("cloudflared creó el registro {name} en lugar de {host}: bórralo en el panel de DNS de Cloudflare"))
            };
        }
        if let Some(before) = line.split(" is already configured to route to your tunnel").next().filter(|_| line.contains("already configured to route to your tunnel")) {
            let name = before.split_whitespace().last().unwrap_or("");
            return if name.eq_ignore_ascii_case(host) { Ok(()) } else { Err(format!("cloudflared usa el registro {name} en lugar de {host}: bórralo en el panel de DNS de Cloudflare")) };
        }
    }
    let last = output.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("sin salida");
    Err(format!("no se pudo apuntar {host} al túnel: {last}"))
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

/// A quick tunnel (random `*.trycloudflare.com`, no account) to capy-web, open only to `mails`,
/// which `cloudflared` checks after an emailed one-time PIN. `config` is an empty file, so the
/// user's `~/.cloudflared/config.yml` does not change what is served.
pub fn cloudflared_quick_args(config: &str, port: u16, v6: bool, mails: Option<&[String]>) -> Result<Vec<String>, String> {
    let mut argv: Vec<String> = vec![
        "tunnel".into(),
        "--no-autoupdate".into(),
        "--grace-period".into(),
        "1s".into(),
        "--config".into(),
        config.into(),
        "--url".into(),
        loopback_origin(port, v6),
    ];
    if let Some(mails) = mails {
        argv.push("--allowed-mail".into());
        argv.push(parse_allowed_mail(&mails.join(","))?.join(","));
    }
    Ok(argv)
}

/// What a line of a protected quick tunnel says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickLine {
    /// The hostname Cloudflare gave it (`name.trycloudflare.com`).
    Host(String),
    /// `cloudflared` confirmed email authentication (`Authentication: One-Time PIN`).
    Protected,
    /// It announced a public quick tunnel: kept only when that is what was asked for.
    Public,
    /// This `cloudflared` has no `--allowed-mail`.
    Unsupported,
    /// The first connection to Cloudflare's edge is up.
    Ready,
    Other,
}

pub fn parse_quick_line(line: &str) -> QuickLine {
    let lower = line.to_ascii_lowercase();
    if lower.contains("registered tunnel connection") {
        return QuickLine::Ready;
    }
    if lower.contains("flag provided but not defined") && lower.contains("allowed-mail") {
        return QuickLine::Unsupported;
    }
    if lower.contains("authentication: one-time pin") {
        return QuickLine::Protected;
    }
    if lower.contains("quick tunnel has been created") && !lower.contains("protected quick tunnel") {
        return QuickLine::Public;
    }
    let host = lower
        .split(|c: char| c.is_whitespace() || c == '|')
        .find_map(|w| w.strip_prefix("https://"))
        .map(|h| h.trim_end_matches('/'))
        .filter(|h| is_quick_host(h));
    match host {
        Some(h) => QuickLine::Host(h.to_owned()),
        None => QuickLine::Other,
    }
}

/// `<name>.trycloudflare.com`, one label in front.
pub fn is_quick_host(host: &str) -> bool {
    host.strip_suffix(".trycloudflare.com").is_some_and(|name| !name.is_empty() && !name.contains('.')) && validate_hostname(host).is_ok()
}

/// Paths of capy-web the Access check asks for: the page and the WebSocket, so an Access app
/// that covers only part of the site is caught.
pub const ACCESS_PROBE_PATHS: [&str; 2] = ["/", "/ws"];

/// One request to `https://<host><path>` without credentials or redirects, printing its headers
/// (`-D -`, to spot capy-web's own `X-Capy-Web` marker) and then the status and where it
/// redirects. `-q` first: the user's `~/.curlrc` (a `location`, a proxy) must not change
/// what is probed.
pub fn access_probe_args(host: &str, path: &str) -> Result<Vec<String>, String> {
    validate_hostname(host)?;
    if !ACCESS_PROBE_PATHS.contains(&path) {
        return Err(format!("ruta de comprobación desconocida: {path}"));
    }
    Ok([
        "-q", "-sS", "--noproxy", "*", "-D", "-", "-o", "/dev/null", "--proto", "=https", "--max-time", "10", "-w", "%{http_code} %{redirect_url}",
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

/// A redirect to the email login of the protected quick tunnel `host`
/// (`https://login.trycloudflare.com/authorize?hostname=<host>&state=…`).
fn is_quick_login(location: &str, host: &str) -> bool {
    let Some(query) = location.strip_prefix("https://login.trycloudflare.com/authorize?") else { return false };
    let query = query.split('#').next().unwrap_or("");
    query.split('&').any(|pair| pair == format!("hostname={host}"))
}

/// Classifies `curl -w "%{http_code} %{redirect_url}"` for a request to `host`.
pub fn classify_access(output: &str, host: &str) -> AccessCheck {
    classify(output, |location| is_access_login(location, host))
}

/// The same for a protected quick tunnel: protected means `cloudflared` sends the visitor to the
/// one-time PIN login for this very hostname.
pub fn classify_quick_access(output: &str, host: &str) -> AccessCheck {
    classify(output, |location| is_quick_login(location, host))
}

/// Header capy-web puts on every response: seen by the probe, capy-web answered with nothing
/// in front, whatever the status (its 421 for an origin not pinned yet included).
pub const CAPY_WEB_MARKER: &str = "x-capy-web:";

/// The probe of an exposed dev port behind Cloudflare Access (named tunnel) or the quick
/// tunnel's login: whatever the dev server answers (a 404, a redirect to its own login, a 500)
/// is the server itself, so open; only the login, a hostname not routed here or a dead origin
/// (cloudflared's 502-504) are not.
pub fn classify_dev(output: &str, host: &str, quick: bool) -> AccessCheck {
    let lines: Vec<&str> = output.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let status = lines.last().copied().unwrap_or("");
    let mut parts = status.splitn(2, ' ');
    let code: u16 = parts.next().and_then(|c| c.parse().ok()).unwrap_or(0);
    let location = parts.next().unwrap_or("").trim();
    let login = if quick { is_quick_login(location, host) } else { is_access_login(location, host) };
    match code {
        301 | 302 | 303 | 307 | 308 if login => AccessCheck::Protected,
        530 | 1033 => AccessCheck::NotRouted,
        502..=504 => AccessCheck::Unreachable,
        100..=599 => AccessCheck::Open,
        _ => AccessCheck::Unreachable,
    }
}

fn classify(output: &str, is_login: impl Fn(&str) -> bool) -> AccessCheck {
    let lines: Vec<&str> = output.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let (status, headers) = lines.split_last().map(|(s, h)| (*s, h)).unwrap_or(("", &[]));
    if headers.iter().any(|h| h.to_ascii_lowercase().starts_with(CAPY_WEB_MARKER)) {
        return AccessCheck::Open;
    }
    let mut parts = status.splitn(2, ' ');
    let code: u16 = parts.next().and_then(|c| c.parse().ok()).unwrap_or(0);
    let location = parts.next().unwrap_or("").trim();
    match code {
        301 | 302 | 303 | 307 | 308 if is_login(location) => AccessCheck::Protected,
        200..=299 => AccessCheck::Open,
        530 | 1033 => AccessCheck::NotRouted,
        _ => AccessCheck::Unreachable,
    }
}

/// The origin (`scheme://host[:port]`, lowercase) of an `http`/`https` URL, which is what a
/// browser sends as `Origin` for pages of that URL. None for anything else.
pub fn origin_of(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let ok = !authority.is_empty() && !authority.contains(['@', '\\']) && !authority.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then(|| format!("{scheme}://{}", authority.to_ascii_lowercase()))
}

/// The `Host` header a browser sends for `origin` (its authority).
pub fn host_of_origin(origin: &str) -> Option<&str> {
    origin.split_once("://").map(|(_, host)| host).filter(|h| !h.is_empty())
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
        assert_eq!(tailscale_serve_off_args(7474), vec!["serve", "--https=7474", "off"]);
        let serve = tailscale_serve_args(7474, false);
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
    fn capy_web_answering_is_open_whatever_its_status() {
        let host = "capy.example.com";
        // capy-web pinned to loopback answers the tunnel's Host with 421: still no login in front.
        let pinned = "HTTP/2 421\r\nx-capy-web: 1\r\ncontent-type: text/plain\r\n\r\n421 ";
        assert_eq!(classify_access(pinned, host), AccessCheck::Open);
        assert_eq!(classify_quick_access("HTTP/1.1 403 Forbidden\r\nX-Capy-Web: 1\r\n\r\n403 ", "a.trycloudflare.com"), AccessCheck::Open);
        let login = "HTTP/2 302\r\nlocation: https://team.cloudflareaccess.com/cdn-cgi/access/login/capy.example.com\r\n\r\n302 https://team.cloudflareaccess.com/cdn-cgi/access/login/capy.example.com";
        assert_eq!(classify_access(login, host), AccessCheck::Protected);
        assert_eq!(classify_access("HTTP/2 530\r\nserver: cloudflare\r\n\r\n530 ", host), AccessCheck::NotRouted);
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
    fn allowed_mail_needs_real_addresses_or_domains() {
        assert_eq!(parse_allowed_mail("Alice@Example.com, *@example.org").unwrap(), vec!["alice@example.com", "*@example.org"]);
        assert_eq!(parse_allowed_mail("a@x.io b@y.io\n").unwrap().len(), 2);
        for bad in ["", " , ", "alice", "@example.com", "alice@", "alice@localhost", "-x@example.com", "a b@x", "*.x@example.com", "a@example.com,--url=http://x", "**@example.com"] {
            assert!(parse_allowed_mail(bad).is_err(), "{bad:?}");
        }
        let many = (0..=MAX_ALLOWED_MAIL).map(|i| format!("u{i}@example.com")).collect::<Vec<_>>().join(",");
        assert!(parse_allowed_mail(&many).is_err());
    }

    #[test]
    fn a_quick_tunnel_is_restricted_to_its_mails_or_explicitly_public() {
        let argv = cloudflared_quick_args("/run/capy/empty.yml", 7474, false, Some(&["alice@example.com".into(), "*@example.org".into()])).unwrap();
        assert_eq!(
            argv,
            vec!["tunnel", "--no-autoupdate", "--grace-period", "1s", "--config", "/run/capy/empty.yml", "--url", "http://127.0.0.1:7474", "--allowed-mail", "alice@example.com,*@example.org"]
        );
        assert!(cloudflared_quick_args("/x", 7474, false, Some(&[])).is_err(), "an empty list is not \"public\"");
        assert!(cloudflared_quick_args("/x", 7474, false, Some(&["".into()])).is_err());
        let public = cloudflared_quick_args("/x", 7474, false, None).unwrap();
        assert_eq!(public, vec!["tunnel", "--no-autoupdate", "--grace-period", "1s", "--config", "/x", "--url", "http://127.0.0.1:7474"]);
    }

    #[test]
    fn reads_cloudflared_version_for_allowed_mail() {
        assert!(supports_allowed_mail("cloudflared version 2026.12.2 (built 2026-12-17-17:19 UTC)"));
        assert!(supports_allowed_mail("cloudflared version 2026.9.2 (built x)"));
        assert!(!supports_allowed_mail("cloudflared version 2026.9.1 (built x)"));
        assert!(!supports_allowed_mail("cloudflared version 2025.11.0"));
        assert!(!supports_allowed_mail("cloudflared version DEV"));
        assert!(!supports_allowed_mail(""));
    }

    #[test]
    fn reads_protected_quick_tunnel_output() {
        // Lines as cloudflared 2026.12.2 prints them.
        let box_url = "2026-12-18T22:03:53Z INF |  https://brave-otter-sample-words.trycloudflare.com                                     |";
        assert_eq!(parse_quick_line(box_url), QuickLine::Host("brave-otter-sample-words.trycloudflare.com".into()));
        assert_eq!(parse_quick_line("2026-12-18T22:03:53Z INF |  Authentication: One-Time PIN (using Cloudflare Access)   |"), QuickLine::Protected);
        assert_eq!(parse_quick_line("INF |  Your protected quick Tunnel has been created! Visit it at (it may take some time to be reachable):  |"), QuickLine::Other);
        assert_eq!(parse_quick_line("INF |  Your quick Tunnel has been created! Visit it at (it may take some time to be reachable):  |"), QuickLine::Public);
        assert_eq!(parse_quick_line("2026-12-18T22:03:54Z INF Registered tunnel connection connIndex=0 location=gru11 protocol=quic"), QuickLine::Ready);
        assert_eq!(parse_quick_line("Incorrect Usage: flag provided but not defined: -allowed-mail"), QuickLine::Unsupported);
        assert_eq!(parse_quick_line("INF Requesting new quick Tunnel on trycloudflare.com..."), QuickLine::Other);
        assert_eq!(parse_quick_line("INF |  https://api.trycloudflare.com/tunnel |"), QuickLine::Other, "a path is not the tunnel");
        assert_eq!(parse_quick_line("INF https://a.b.trycloudflare.com"), QuickLine::Other);
        assert_eq!(parse_quick_line("INF https://trycloudflare.com.evil.com"), QuickLine::Other);
    }

    #[test]
    fn classifies_the_quick_tunnel_probe() {
        let host = "brave-otter.trycloudflare.com";
        assert_eq!(classify_quick_access("302 https://login.trycloudflare.com/authorize?hostname=brave-otter.trycloudflare.com&state=4u_u", host), AccessCheck::Protected);
        assert_eq!(classify_quick_access("200 ", host), AccessCheck::Open);
        assert_eq!(classify_quick_access("530 ", host), AccessCheck::NotRouted);
        for fake in [
            "302 https://login.trycloudflare.com/authorize?hostname=other.trycloudflare.com&state=x",
            "302 https://login.trycloudflare.com/authorize?hostname=brave-otter.trycloudflare.com.evil.com&state=x",
            "302 https://login.trycloudflare.com.evil.com/authorize?hostname=brave-otter.trycloudflare.com",
            "302 https://evil.com/?https://login.trycloudflare.com/authorize?hostname=brave-otter.trycloudflare.com",
            "302 http://login.trycloudflare.com/authorize?hostname=brave-otter.trycloudflare.com",
        ] {
            assert_ne!(classify_quick_access(fake, host), AccessCheck::Protected, "{fake}");
        }
        assert_ne!(classify_access("302 https://login.trycloudflare.com/authorize?hostname=capy.example.com&state=x", "capy.example.com"), AccessCheck::Protected, "a named tunnel needs Access");
    }

    #[test]
    fn the_origin_of_a_url_is_scheme_and_authority() {
        assert_eq!(origin_of("https://Capy.Example.com/#token=x").as_deref(), Some("https://capy.example.com"));
        assert_eq!(origin_of("https://pc.tail1234.ts.net:7474/").as_deref(), Some("https://pc.tail1234.ts.net:7474"));
        assert_eq!(origin_of("http://127.0.0.1:7475").as_deref(), Some("http://127.0.0.1:7475"));
        for bad in ["", "capy.example.com", "ftp://x.com", "https://", "https://a@evil.com/", "https://a b.com/", "javascript://x"] {
            assert_eq!(origin_of(bad), None, "{bad:?}");
        }
        assert_eq!(host_of_origin("https://pc.ts.net:7474"), Some("pc.ts.net:7474"));
        assert_eq!(host_of_origin("https://"), None);
    }

    #[test]
    fn ingress_for_several_exposed_ports() {
        let cfg = cloudflared_ingress(&[("dev-5173.example.net".into(), 5173, true), ("dev-3000.example.net".into(), 3000, false)]).unwrap();
        assert_eq!(
            cfg,
            "ingress:\n  - hostname: dev-5173.example.net\n    service: http://[::1]:5173\n  - hostname: dev-3000.example.net\n    service: http://127.0.0.1:3000\n  - service: http_status:404\n"
        );
        assert_eq!(cloudflared_config("capy.example.net", 7474).unwrap(), cloudflared_ingress(&[("capy.example.net".into(), 7474, false)]).unwrap());
        assert!(cloudflared_ingress(&[]).is_err());
        assert!(cloudflared_ingress(&[("a.example.net".into(), 1, false), ("A.example.net".into(), 2, false)]).is_err(), "one rule per hostname");
        assert!(cloudflared_ingress(&[("bad host\n  - service: x".into(), 1, false)]).is_err());
        assert!(cloudflared_ingress(&[("a.example.net".into(), 0, false)]).is_err());
        assert_eq!(tailscale_serve_args(5173, true), vec!["serve", "--https=5173", "http://[::1]:5173"]);
        assert_eq!(cloudflared_quick_args("/x", 5173, true, None).unwrap()[7], "http://[::1]:5173");
        assert_ne!(PORTS_TUNNEL, "capy");
    }

    #[test]
    fn a_dev_server_answering_anything_is_open() {
        let host = "dev-5173.example.net";
        let access = format!("302 https://team.cloudflareaccess.com/cdn-cgi/access/login/{host}?kid=1");
        assert_eq!(classify_dev(&access, host, false), AccessCheck::Protected);
        for status in ["200 ", "404 ", "500 ", "302 https://dev-5173.example.net/login", "401 "] {
            assert_eq!(classify_dev(status, host, false), AccessCheck::Open, "{status}");
        }
        assert_eq!(classify_dev("502 ", host, false), AccessCheck::Unreachable, "nothing listens on the port");
        assert_eq!(classify_dev("530 ", host, false), AccessCheck::NotRouted);
        assert_eq!(classify_dev("000 ", host, false), AccessCheck::Unreachable);
        let quick = "brave-otter-sample-words.trycloudflare.com";
        let login = format!("302 https://login.trycloudflare.com/authorize?hostname={quick}&state=x");
        assert_eq!(classify_dev(&login, quick, true), AccessCheck::Protected);
        assert_eq!(classify_dev(&login, quick, false), AccessCheck::Open, "a quick login is not Access");
    }

    #[test]
    fn the_keyring_config_keeps_valid_fields_only() {
        let c = CloudflareConfig::from_json(r#"{"tunnel":"capy","hostname":"capy.example.net","allowedMail":"a@example.com","extra":1}"#);
        assert_eq!(c, CloudflareConfig { tunnel: Some("capy".into()), hostname: Some("capy.example.net".into()), allowed_mail: Some("a@example.com".into()), quick: false });
        assert!(CloudflareConfig::from_json(r#"{"quick":true}"#).quick);
        let bad = CloudflareConfig::from_json(r#"{"tunnel":"--url","hostname":"https://x","allowedMail":"nope"}"#);
        assert_eq!(bad, CloudflareConfig::default());
        assert_eq!(CloudflareConfig::from_json("not json"), CloudflareConfig::default());
        assert_eq!(serde_json::to_value(&c).unwrap()["allowedMail"], "a@example.com");
    }

    #[test]
    fn reads_cert_pem_without_showing_the_token() {
        let json = r#"{"zoneID":"0123456789abcdef0123456789abcdef","accountID":"acc","apiToken":"secret-token"}"#;
        let b64 = {
            // Encoder for the fixture only.
            const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut s = String::new();
            for chunk in json.as_bytes().chunks(3) {
                let n = chunk.iter().enumerate().fold(0u32, |a, (i, b)| a | (*b as u32) << (16 - 8 * i));
                for i in 0..4 {
                    s.push(if i <= chunk.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
                }
            }
            s
        };
        let pem = format!("-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n-----BEGIN ARGO TUNNEL TOKEN-----\n{}\n{}\n-----END ARGO TUNNEL TOKEN-----\n", &b64[..40], &b64[40..]);
        let cert = parse_cert_pem(&pem).unwrap();
        assert_eq!((cert.zone_id.as_str(), cert.account_id.as_str(), cert.api_token.as_str()), ("0123456789abcdef0123456789abcdef", "acc", "secret-token"));
        assert!(!format!("{cert:?}").contains("secret-token"));
        assert_eq!(parse_cert_pem("garbage"), None);
        assert_eq!(parse_cert_pem("-----BEGIN ARGO TUNNEL TOKEN-----\n!!!\n-----END ARGO TUNNEL TOKEN-----"), None);
    }

    #[test]
    fn lists_active_zones_from_the_api() {
        let list = r#"{"success":true,"result":[{"name":"example.net","status":"active"},{"name":"Pending.dev","status":"pending"},{"name":"bad name","status":"active"}]}"#;
        assert_eq!(parse_zones(list), vec!["example.net"]);
        assert_eq!(parse_zones(r#"{"success":true,"result":{"name":"example.org","status":"active"}}"#), vec!["example.org"]);
        assert!(parse_zones(r#"{"success":false,"errors":[{"code":10000}]}"#).is_empty());
        assert!(parse_zones("nope").is_empty());
        let api = cloudflare_api_args("/zones?per_page=50").unwrap();
        assert_eq!(api[0], "-q");
        assert!(api.windows(2).any(|w| w == ["-H", "@-"]), "the token goes through stdin");
        assert!(!api.iter().any(|a| a.to_ascii_lowercase().contains("bearer")));
        assert!(cloudflare_api_args("/zones; rm -rf").is_err() && cloudflare_api_args("https://evil").is_err());
    }

    #[test]
    fn a_hostname_must_be_under_one_of_the_zones() {
        let zones = vec!["example.net".to_string(), "dev.example.net".to_string()];
        assert_eq!(zone_of("capy.example.net", &zones), Some("example.net"));
        assert_eq!(zone_of("a.dev.example.net", &zones), Some("dev.example.net"));
        assert_eq!(zone_of("example.net", &zones), None, "never the apex");
        assert_eq!(zone_of("capy.example.com", &zones), None);
        assert_eq!(zone_of("xexample.net", &zones), None);
    }

    #[test]
    fn setup_commands_and_route_output() {
        assert_eq!(cloudflared_create_args("capy").unwrap(), vec!["tunnel", "create", "capy"]);
        assert_eq!(cloudflared_route_args("capy", "capy.example.net").unwrap(), vec!["tunnel", "route", "dns", "capy", "capy.example.net"]);
        assert!(cloudflared_route_args("--overwrite-dns", "capy.example.net").is_err());
        let host = "capy.example.net";
        assert!(check_route_output("2026-12-20T00:36:30Z INF Added CNAME capy.example.net which will route to this tunnel tunnelID=c36", host).is_ok());
        assert!(check_route_output("INF capy.example.net is already configured to route to your tunnel tunnelID=c36", host).is_ok());
        assert!(check_route_output("INF capy.other.com.example.net is already configured to route to your tunnel tunnelID=c36", "capy.other.com").is_err(), "the whole name, not a substring");
        let wrong = check_route_output("INF Added CNAME capy.example.com.example.net which will route to this tunnel", "capy.example.com").unwrap_err();
        assert!(wrong.contains("capy.example.com.example.net"));
        assert!(check_route_output("ERR Failed to add route: code: 1003, reason: An A, AAAA, or CNAME record with that host already exists.", host).unwrap_err().contains("1003"));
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
