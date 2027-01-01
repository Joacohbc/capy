//! Authentication, Origin validation and safe static file resolution for `capy-web`.

use std::path::{Component, Path, PathBuf};

pub const MIN_TOKEN_LEN: usize = 16;

/// Validates a user-supplied session token: at least 16 chars, ASCII `[A-Za-z0-9_-]` only,
/// preventing empty tokens and `Set-Cookie` header injection.
pub fn validate_token(token: &str) -> Result<(), String> {
    if token.len() < MIN_TOKEN_LEN {
        return Err(format!("el token debe tener al menos {MIN_TOKEN_LEN} caracteres"));
    }
    if !token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err("el token solo admite caracteres [A-Za-z0-9_-]".into());
    }
    Ok(())
}

/// Generates a 256-bit cryptographically random hex token.
pub fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).expect("OS randomness unavailable");
    let mut out = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Constant-time comparison for bearer/cookie tokens.
pub fn ct_eq(a: &str, b: &str) -> bool {
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Validates that a WebSocket `Origin` header matches the `Host` header (mitigates CSWSH).
pub fn origin_allowed(origin: Option<&str>, host: Option<&str>) -> bool {
    let (Some(origin), Some(host)) = (origin, host) else {
        return false;
    };
    let origin = origin.trim().trim_end_matches('/');
    let host = host.trim();
    if host.is_empty() {
        return false;
    }
    let rest = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    rest.is_some_and(|h| h.eq_ignore_ascii_case(host))
}

/// `origin_allowed`, and when the desktop pinned an origin (`allowed`), the request must come
/// from exactly that one: the medium the user chose (loopback, Tailscale or Cloudflare).
pub fn origin_pinned(origin: Option<&str>, host: Option<&str>, allowed: Option<&str>) -> bool {
    origin_allowed(origin, host)
        && allowed.is_none_or(|allowed| origin.and_then(capy_core::tunnel::origin_of).is_some_and(|o| o.eq_ignore_ascii_case(allowed)))
}

/// With a pinned origin, any request (the page too) must name its host: a request through
/// another medium (the loopback URL while a tunnel is chosen, another hostname routed to the
/// tunnel) gets nothing.
pub fn host_pinned(host: Option<&str>, allowed: Option<&str>) -> bool {
    match allowed {
        None => true,
        Some(allowed) => host.zip(capy_core::tunnel::host_of_origin(allowed)).is_some_and(|(h, a)| h.trim().eq_ignore_ascii_case(a)),
    }
}

/// Resolves a URL path inside `dist_dir`, rejecting traversal or escapes outside `dist_dir`.
pub fn resolve_static_path(dist_dir: &Path, target: &str) -> Option<PathBuf> {
    let raw_path = target.split('?').next().unwrap_or("/");
    let rel = raw_path.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    if rel.contains('\0') || rel.contains('\\') || rel.contains("%2e") || rel.contains("%2E") {
        return None;
    }
    let rel_path = Path::new(rel);
    for comp in rel_path.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return None,
        }
    }
    let root = dist_dir.canonicalize().ok()?;
    let candidate = root.join(rel_path).canonicalize().ok()?;
    if candidate.starts_with(&root) && candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

/// Where capy-web looks for its UI bundle, in order: next to the binary, then where install.sh
/// puts it. Never a path relative to the current folder in a release: run inside a cloned repo,
/// that repo's `app/dist` would be served as capy and read the token. Development builds also
/// try `./app/dist` (the repository's), last.
pub fn dist_candidates(exe: &Path, data_home: Option<&Path>, home: Option<&Path>, release: bool) -> Vec<PathBuf> {
    let bin = exe.parent().unwrap_or(Path::new("/"));
    let mut out = vec![bin.join("dist"), bin.parent().unwrap_or(bin).join("share/capy/dist")];
    // install.sh's own default, whatever CAPY_BIN_DIR was.
    match (data_home, home) {
        (Some(d), _) => out.push(d.join("capy/dist")),
        (None, Some(h)) => out.push(h.join(".local/share/capy/dist")),
        (None, None) => {}
    }
    if !release {
        out.push(PathBuf::from("app/dist"));
    }
    out
}

pub fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "json" => "application/json; charset=utf-8",
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn token_is_64_hex_chars_and_unique() {
        let a = generate_token();
        let b = generate_token();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn constant_time_compare_works() {
        assert!(ct_eq("abc123", "abc123"));
        assert!(!ct_eq("abc123", "abc124"));
        assert!(!ct_eq("abc", "abcd"));
    }

    #[test]
    fn token_validation_rejects_short_and_unsafe_chars() {
        assert!(validate_token("0123456789abcdef").is_ok());
        assert!(validate_token("short").is_err());
        assert!(validate_token("0123456789abcdef; Path=/").is_err());
        assert!(validate_token("0123456789abcdef\r\nX-Injected: 1").is_err());
    }

    #[test]
    fn a_release_never_serves_a_bundle_from_the_current_folder() {
        let exe = Path::new("/home/u/.local/bin/capy-web");
        let release = dist_candidates(exe, None, None, true);
        assert_eq!(release, vec![PathBuf::from("/home/u/.local/bin/dist"), PathBuf::from("/home/u/.local/share/capy/dist")]);
        assert!(release.iter().all(|p| p.is_absolute()));
        assert_eq!(dist_candidates(exe, Some(Path::new("/d")), None, false).last().unwrap(), &PathBuf::from("app/dist"));
        let custom_bin = dist_candidates(Path::new("/opt/bin/capy-web"), None, Some(Path::new("/home/u")), true);
        assert_eq!(custom_bin.last().unwrap(), &PathBuf::from("/home/u/.local/share/capy/dist"), "install.sh's default with a custom CAPY_BIN_DIR");
    }

    #[test]
    fn origin_must_match_host() {
        assert!(origin_allowed(Some("http://127.0.0.1:7474"), Some("127.0.0.1:7474")));
        assert!(origin_allowed(Some("https://mybox.ts.net:7474/"), Some("mybox.ts.net:7474")));
        assert!(!origin_allowed(Some("http://evil.example"), Some("127.0.0.1:7474")));
        assert!(!origin_allowed(None, Some("127.0.0.1:7474")));
        assert!(!origin_allowed(Some("http://127.0.0.1:7474"), None));
    }

    #[test]
    fn a_pinned_origin_admits_that_medium_only() {
        let local = Some("http://127.0.0.1:7474");
        assert!(origin_pinned(local, Some("127.0.0.1:7474"), local));
        let tunnel = Some("https://abc.trycloudflare.com");
        assert!(origin_pinned(tunnel, Some("abc.trycloudflare.com"), tunnel));
        assert!(!origin_pinned(local, Some("127.0.0.1:7474"), tunnel), "the loopback page once a tunnel is chosen");
        assert!(!origin_pinned(Some("https://other.trycloudflare.com"), Some("other.trycloudflare.com"), tunnel));
        assert!(!origin_pinned(Some("http://abc.trycloudflare.com"), Some("abc.trycloudflare.com"), tunnel), "scheme counts");
        assert!(origin_pinned(Some("http://x:1"), Some("x:1"), None), "standalone capy-web keeps Origin == Host");
        assert!(host_pinned(Some("abc.trycloudflare.com"), tunnel));
        assert!(host_pinned(Some("ABC.trycloudflare.com "), tunnel));
        assert!(!host_pinned(Some("127.0.0.1:7474"), tunnel));
        assert!(!host_pinned(None, tunnel));
        assert!(host_pinned(Some("anything"), None));
    }

    #[test]
    fn origin_matches_behind_the_remote_access_proxies() {
        // tailscale serve and cloudflared keep the browser's Host (D47).
        assert!(origin_allowed(Some("https://pc.tail1234.ts.net:7474"), Some("pc.tail1234.ts.net:7474")));
        assert!(origin_allowed(Some("https://capy.example.com"), Some("capy.example.com")));
        assert!(origin_allowed(Some("http://100.101.102.103:7474"), Some("100.101.102.103:7474")));
        assert!(!origin_allowed(Some("https://evil.example.com"), Some("capy.example.com")));
        assert!(!origin_allowed(Some("https://capy.example.com.evil.com"), Some("capy.example.com")));
        assert!(!origin_allowed(Some("https://capy.example.com:8443"), Some("capy.example.com")));
    }

    #[test]
    fn static_path_blocks_traversal() {
        let dir = std::env::temp_dir().join(format!("capy-web-static-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("assets")).unwrap();
        fs::write(dir.join("index.html"), "<html>").unwrap();
        fs::write(dir.join("assets/app.js"), "console.log(1)").unwrap();

        assert!(resolve_static_path(&dir, "/").unwrap().ends_with("index.html"));
        assert!(resolve_static_path(&dir, "/assets/app.js?v=1").unwrap().ends_with("app.js"));
        assert!(resolve_static_path(&dir, "/../etc/passwd").is_none());
        assert!(resolve_static_path(&dir, "/assets/../../etc/passwd").is_none());
        assert!(resolve_static_path(&dir, "/%2e%2e/etc/passwd").is_none());
        assert!(resolve_static_path(&dir, "/missing.js").is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
