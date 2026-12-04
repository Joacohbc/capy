//! GitHub CLI (`gh`) pull requests for the Git view: list and checkout, never prompting.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::git::{self, CompareFile, CompareSummary, Diff, DiffTarget, Hunk};

pub const PR_STATES: [&str; 4] = ["open", "closed", "merged", "all"];
const PR_FIELDS: &str = "number,title,author,state,isDraft,headRefName,baseRefName,headRefOid,baseRefOid,additions,deletions,changedFiles,updatedAt,url";
const PR_LIMIT: &str = "50";
pub const MAX_PR_DIFF_BYTES: usize = 20 * 1024 * 1024;
const PR_DIFF_CACHE_TTL: Duration = Duration::from_secs(60);

struct CachedPrDiff {
    root: PathBuf,
    number: u32,
    fetched_at: Instant,
    raw: String,
}

static PR_DIFF_CACHE: OnceLock<Mutex<Option<CachedPrDiff>>> = OnceLock::new();
pub const MAX_MARKDOWN_BYTES: usize = 400 * 1024;
pub const MAX_MARKDOWN_HTML_BYTES: usize = 4 * 1024 * 1024;
const GITHUB_MARKDOWN_URL: &str = "https://api.github.com/markdown";
const CURL_TIMEOUT_SECS: &str = "15";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubMarkdown {
    pub html: String,
    pub authenticated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Author {
    #[serde(default)]
    pub login: String,
}

/// One row of `gh pr list --json`, with the field names `gh` uses (the UI reads them as is).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub number: u32,
    pub title: String,
    #[serde(default)]
    pub author: Author,
    pub state: String,
    #[serde(default)]
    pub is_draft: bool,
    pub head_ref_name: String,
    #[serde(default)]
    pub base_ref_name: String,
    #[serde(default)]
    pub head_ref_oid: String,
    #[serde(default)]
    pub base_ref_oid: String,
    #[serde(default)]
    pub additions: u32,
    #[serde(default)]
    pub deletions: u32,
    #[serde(default)]
    pub changed_files: u32,
    pub updated_at: String,
    pub url: String,
}

fn gh(root: &Path) -> Command {
    let mut c = Command::new("gh");
    c.current_dir(root).env("GH_PROMPT_DISABLED", "1").stdin(Stdio::null());
    crate::env::scrub_agent_markers(&mut c);
    c
}

pub fn available() -> bool {
    Command::new("gh").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

pub fn parse_prs(json: &[u8]) -> Result<Vec<PullRequest>, String> {
    serde_json::from_slice(json).map_err(|e| format!("salida de gh inválida: {e}"))
}

/// `None` when `gh` is not installed, so the UI can show its `no gh` badge.
pub fn prs(root: &Path, state: &str, query: &str) -> Result<Option<Vec<PullRequest>>, String> {
    if !available() {
        return Ok(None);
    }
    let state = if PR_STATES.contains(&state) { state } else { "open" };
    let mut c = gh(root);
    c.args(["pr", "list", "--limit", PR_LIMIT, "--json", PR_FIELDS, "--state", state]);
    if !query.trim().is_empty() {
        c.arg("--search").arg(query.trim());
    }
    let out = c.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    parse_prs(&out.stdout).map(Some)
}

pub fn checkout(root: &Path, number: u32) -> Result<(), String> {
    let out = gh(root).args(["pr", "checkout", &number.to_string()]).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

fn fetch_pr_diff_raw(root: &Path, number: u32) -> Result<String, String> {
    let cache = PR_DIFF_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some(entry) = guard.as_ref() {
            if entry.root == root && entry.number == number && entry.fetched_at.elapsed() < PR_DIFF_CACHE_TTL {
                return Ok(entry.raw.clone());
            }
        }
    }
    let mut child = gh(root)
        .args(["pr", "diff", &number.to_string(), "--color=never"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("no se pudo ejecutar gh: {e}"))?;
    let mut buf = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        stdout
            .take((MAX_PR_DIFF_BYTES + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|e| format!("error al leer el diff del PR #{number}: {e}"))?;
    }
    if buf.len() > MAX_PR_DIFF_BYTES {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!(
            "el diff del PR supera el límite de {} MB",
            MAX_PR_DIFF_BYTES / (1024 * 1024)
        ));
    }
    let mut stderr = Vec::new();
    if let Some(err) = child.stderr.take() {
        let _ = err.take(64 * 1024).read_to_end(&mut stderr);
    }
    let status = child.wait().map_err(|e| format!("error al esperar gh: {e}"))?;
    if !status.success() {
        let err = String::from_utf8_lossy(&stderr).trim().to_string();
        return Err(if err.is_empty() { format!("no se pudo obtener el diff del PR #{number}") } else { err });
    }
    let raw = String::from_utf8_lossy(&buf).into_owned();
    if let Ok(mut guard) = cache.lock() {
        *guard = Some(CachedPrDiff {
            root: root.to_path_buf(),
            number,
            fetched_at: Instant::now(),
            raw: raw.clone(),
        });
    }
    Ok(raw)
}

struct UnifiedSection<'a> {
    status: char,
    path: String,
    orig: Option<String>,
    additions: u32,
    deletions: u32,
    binary: bool,
    body: &'a str,
}

fn unquote_git_path(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        trimmed[1..trimmed.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\")
    } else {
        trimmed.to_string()
    }
}

fn strip_ab_prefix(s: &str, prefix: &str) -> String {
    let unquoted = unquote_git_path(s);
    unquoted.strip_prefix(prefix).unwrap_or(&unquoted).to_string()
}

fn parse_diff_git_header(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("diff --git ")?;
    // Standard format: `a/<old> b/<new>` (also handles quoted paths `"a/..." "b/..."`).
    if let Some(idx) = rest.find(" b/") {
        let a = strip_ab_prefix(&rest[..idx], "a/");
        let b = strip_ab_prefix(&rest[idx + 1..], "b/");
        return Some((a, b));
    }
    if let Some(idx) = rest.find(" \"b/") {
        let a = strip_ab_prefix(&rest[..idx], "a/");
        let b = strip_ab_prefix(&rest[idx + 1..], "b/");
        return Some((a, b));
    }
    None
}

fn split_unified_sections(raw: &str) -> Vec<UnifiedSection<'_>> {
    let mut starts = Vec::new();
    let mut offset = 0usize;
    for line in raw.split_inclusive('\n') {
        if line.starts_with("diff --git ") {
            starts.push(offset);
        }
        offset += line.len();
    }
    let mut sections = Vec::with_capacity(starts.len());
    for (i, &start) in starts.iter().enumerate() {
        let end = starts.get(i + 1).copied().unwrap_or(raw.len());
        let chunk = &raw[start..end];
        let mut lines = chunk.lines();
        let Some(first) = lines.next() else { continue };
        let (mut old_path, mut new_path) = parse_diff_git_header(first).unwrap_or_default();
        let mut status = 'M';
        let mut binary = false;
        let mut additions = 0u32;
        let mut deletions = 0u32;
        let mut in_hunk = false;

        for line in lines {
            if line.starts_with("@@ ") {
                in_hunk = true;
                continue;
            }
            if !in_hunk {
                if line.starts_with("new file mode ") {
                    status = 'A';
                } else if line.starts_with("deleted file mode ") {
                    status = 'D';
                } else if let Some(from) = line.strip_prefix("rename from ") {
                    status = 'R';
                    old_path = unquote_git_path(from);
                } else if let Some(to) = line.strip_prefix("rename to ") {
                    status = 'R';
                    new_path = unquote_git_path(to);
                } else if line.starts_with("Binary files ") || line == "GIT binary patch" {
                    binary = true;
                }
            } else if line.starts_with('+') && !line.starts_with("+++ ") {
                additions = additions.saturating_add(1);
            } else if line.starts_with('-') && !line.starts_with("--- ") {
                deletions = deletions.saturating_add(1);
            }
        }

        let path = if new_path.is_empty() { old_path.clone() } else { new_path };
        if path.is_empty() {
            continue;
        }
        let orig = if status == 'R' && !old_path.is_empty() && old_path != path {
            Some(old_path)
        } else {
            None
        };
        sections.push(UnifiedSection { status, path, orig, additions, deletions, binary, body: chunk });
    }
    sections
}

/// Parses file summaries from a unified diff (e.g. `gh pr diff`), enforcing `limit`.
pub fn parse_unified_diff_files(raw: &str, limit: usize) -> (Vec<CompareFile>, bool) {
    let sections = split_unified_sections(raw);
    let truncated = sections.len() > limit;
    let files = sections
        .into_iter()
        .take(limit)
        .map(|s| CompareFile {
            status: s.status,
            path: s.path,
            orig: s.orig,
            additions: if s.binary { None } else { Some(s.additions) },
            deletions: if s.binary { None } else { Some(s.deletions) },
        })
        .collect();
    (files, truncated)
}

/// Extracts one file's reconstructed original/modified text and hunk positions from a unified diff.
pub fn extract_file_from_unified_diff(raw: &str, path: &str, orig: Option<&str>) -> Option<Diff> {
    let section = split_unified_sections(raw).into_iter().find(|s| {
        s.path == path && (orig.is_none() || s.orig.as_deref() == orig)
    })?;
    if section.binary {
        return Some(Diff {
            original: String::new(),
            modified: String::new(),
            hunks: Vec::new(),
            binary: true,
            patch_only: true,
        });
    }

    let mut orig_lines: Vec<String> = Vec::new();
    let mut mod_lines: Vec<String> = Vec::new();
    let mut hunks: Vec<Hunk> = Vec::new();
    let mut in_hunk = false;
    let mut cur_old_start = 1u32;
    let mut cur_new_start = 1u32;
    let mut cur_old_count = 0u32;
    let mut cur_new_count = 0u32;

    let flush_hunk = |hunks: &mut Vec<Hunk>, in_hunk: bool, os: u32, ol: u32, ns: u32, nl: u32| {
        if in_hunk {
            hunks.push(Hunk { old_start: os, old_lines: ol, new_start: ns, new_lines: nl });
        }
    };

    for line in section.body.lines() {
        if line.starts_with("@@ ") {
            flush_hunk(&mut hunks, in_hunk, cur_old_start, cur_old_count, cur_new_start, cur_new_count);
            if in_hunk {
                orig_lines.push(String::new());
                mod_lines.push(String::new());
            }
            in_hunk = true;
            cur_old_start = (orig_lines.len() as u32) + 1;
            cur_new_start = (mod_lines.len() as u32) + 1;
            cur_old_count = 0;
            cur_new_count = 0;
            continue;
        }
        if !in_hunk {
            continue;
        }
        if let Some(rest) = line.strip_prefix(' ') {
            orig_lines.push(rest.to_string());
            mod_lines.push(rest.to_string());
            cur_old_count += 1;
            cur_new_count += 1;
        } else if let Some(rest) = line.strip_prefix('-') {
            orig_lines.push(rest.to_string());
            cur_old_count += 1;
        } else if let Some(rest) = line.strip_prefix('+') {
            mod_lines.push(rest.to_string());
            cur_new_count += 1;
        }
    }
    flush_hunk(&mut hunks, in_hunk, cur_old_start, cur_old_count, cur_new_start, cur_new_count);

    let mut original = orig_lines.join("\n");
    if !orig_lines.is_empty() {
        original.push('\n');
    }
    let mut modified = mod_lines.join("\n");
    if !mod_lines.is_empty() {
        modified.push('\n');
    }
    Some(Diff { original, modified, hunks, binary: false, patch_only: true })
}

fn local_pr_pair<'a>(root: &Path, base_oid: Option<&'a str>, head_oid: Option<&'a str>) -> Option<(&'a str, &'a str)> {
    let b = base_oid?.trim();
    let h = head_oid?.trim();
    if b.is_empty() || h.is_empty() {
        return None;
    }
    if git::has_commit(root, b) && git::has_commit(root, h) {
        Some((b, h))
    } else {
        None
    }
}

/// Lists changed files of a PR without modifying the working tree.
/// Uses local git when both commit OIDs exist locally, otherwise falls back to `gh pr diff`.
pub fn pr_files(
    root: &Path,
    number: u32,
    base_oid: Option<&str>,
    head_oid: Option<&str>,
) -> Result<CompareSummary, String> {
    if let Some((b, h)) = local_pr_pair(root, base_oid, head_oid) {
        if let Ok(summary) = git::compare_files(root, b, h, true) {
            return Ok(summary);
        }
    }
    let raw = fetch_pr_diff_raw(root, number)?;
    let (files, truncated) = parse_unified_diff_files(&raw, git::MAX_COMPARE_FILES);
    Ok(CompareSummary {
        base: base_oid.unwrap_or("").to_string(),
        head: head_oid.unwrap_or("").to_string(),
        resolved_base: base_oid.unwrap_or("").to_string(),
        resolved_head: head_oid.unwrap_or("").to_string(),
        three_dot: true,
        from_patch: true,
        files,
        truncated,
        commits: 0,
    })
}

/// Diff of one file in a PR without modifying the working tree.
/// Uses local git when both commit OIDs exist locally, otherwise extracts the file from `gh pr diff`.
pub fn pr_file_diff(
    root: &Path,
    number: u32,
    base_oid: Option<&str>,
    head_oid: Option<&str>,
    path: &str,
    orig: Option<&str>,
) -> Result<Diff, String> {
    if let Some((b, h)) = local_pr_pair(root, base_oid, head_oid) {
        if let Ok(diff) = git::compare_diff(root, b, h, path, orig, true) {
            return Ok(diff);
        }
    }
    let raw = fetch_pr_diff_raw(root, number)?;
    extract_file_from_unified_diff(&raw, path, orig)
        .ok_or_else(|| format!("archivo no encontrado en el diff del PR #{number}: {path}"))
}

/// Loads a bounded batch of file diffs for a PR without modifying the working tree.
pub fn pr_diff_batch(
    root: &Path,
    number: u32,
    base_oid: Option<&str>,
    head_oid: Option<&str>,
    files: &[DiffTarget],
) -> Result<Vec<Diff>, String> {
    if files.len() > git::MAX_DIFF_BATCH {
        return Err(format!("lote demasiado grande (máximo {} archivos)", git::MAX_DIFF_BATCH));
    }
    if let Some((b, h)) = local_pr_pair(root, base_oid, head_oid) {
        if let Ok(diffs) = git::compare_diff_batch(root, b, h, files, true) {
            return Ok(diffs);
        }
    }
    let raw = fetch_pr_diff_raw(root, number)?;
    Ok(files
        .iter()
        .map(|f| {
            extract_file_from_unified_diff(&raw, &f.path, f.orig.as_deref()).unwrap_or(Diff {
                original: String::new(),
                modified: String::new(),
                hunks: Vec::new(),
                binary: false,
                patch_only: true,
            })
        })
        .collect())
}

/// Extracts `owner/repo` from a GitHub git remote URL (SSH or HTTPS).
pub fn parse_github_repo(remote_url: &str) -> Option<String> {
    let trimmed = remote_url.trim().trim_end_matches('/');
    let rest = trimmed
        .strip_prefix("git@github.com:")
        .or_else(|| trimmed.strip_prefix("ssh://git@github.com/"))
        .or_else(|| trimmed.strip_prefix("https://github.com/"))
        .or_else(|| trimmed.strip_prefix("http://github.com/"))?;
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let mut parts = rest.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    if parts.next().is_some() || owner.is_empty() || repo.is_empty() {
        return None;
    }
    let valid = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    if !valid(owner) || !valid(repo) {
        return None;
    }
    Some(format!("{owner}/{repo}"))
}

/// Best-effort detection of `owner/repo` from `git remote get-url origin` near `path`.
pub fn detect_github_context(path: &Path) -> Option<String> {
    let dir = if path.is_dir() { path } else { path.parent()? };
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args(["remote", "get-url", "origin"])
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    crate::env::scrub_agent_markers(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    parse_github_repo(&String::from_utf8_lossy(&out.stdout))
}

/// Builds the JSON payload for `POST /markdown` (mode `markdown`, matching GitHub repo files/READMEs),
/// enforcing GitHub's 400 KB limit.
pub fn build_markdown_payload(text: &str, context: Option<&str>) -> Result<Vec<u8>, String> {
    if text.len() > MAX_MARKDOWN_BYTES {
        return Err(format!(
            "el archivo supera el límite de {} KB de la API de GitHub",
            MAX_MARKDOWN_BYTES / 1024
        ));
    }
    let mut body = serde_json::Map::new();
    body.insert("text".into(), serde_json::Value::String(text.to_string()));
    body.insert("mode".into(), serde_json::Value::String("markdown".into()));
    if let Some(ctx) = context.map(str::trim).filter(|c| !c.is_empty()) {
        body.insert("context".into(), serde_json::Value::String(ctx.to_string()));
    }
    serde_json::to_vec(&body).map_err(|e| format!("no se pudo serializar el pedido: {e}"))
}

fn check_html_size(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() > MAX_MARKDOWN_HTML_BYTES {
        return Err("la respuesta de la API de GitHub es demasiado grande".into());
    }
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

/// Parses `curl -w "\n%{http_code}"` stdout into rendered HTML or a Spanish error message.
pub fn parse_curl_markdown_response(raw: &[u8]) -> Result<String, String> {
    let split = raw.iter().rposition(|&b| b == b'\n').ok_or_else(|| "respuesta inesperada de GitHub".to_string())?;
    let (body, code_bytes) = (&raw[..split], &raw[split + 1..]);
    let status: u16 = std::str::from_utf8(code_bytes)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .ok_or_else(|| "respuesta inesperada de GitHub".to_string())?;
    match status {
        200 => check_html_size(body),
        403 | 429 => Err("límite de la API de GitHub alcanzado; inicia sesión con «gh auth login» para ampliarlo".into()),
        422 => Err("GitHub rechazó el contenido Markdown (HTTP 422)".into()),
        _ => Err(format!("la API de GitHub devolvió HTTP {status}")),
    }
}

fn run_with_stdin(cmd: &mut Command, payload: &[u8]) -> Result<std::process::Output, std::io::Error> {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::env::scrub_agent_markers(cmd);
    let mut child = cmd.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload);
    }
    child.wait_with_output()
}

fn render_via_gh(payload: &[u8]) -> Result<Option<String>, String> {
    let mut cmd = Command::new("gh");
    cmd.env("GH_PROMPT_DISABLED", "1").args([
        "api",
        "-X",
        "POST",
        "/markdown",
        "-H",
        "Accept: text/html",
        "--input",
        "-",
    ]);
    let out = match run_with_stdin(&mut cmd, payload) {
        Ok(o) => o,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Ok(None),
    };
    if out.status.success() {
        return check_html_size(&out.stdout).map(Some);
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    // Unauthenticated `gh` should fall back cleanly to `curl`.
    if stderr.contains("gh auth login") || stderr.contains("not logged") || stderr.contains("401") {
        return Ok(None);
    }
    if stderr.contains("403") || stderr.contains("429") || stderr.to_lowercase().contains("rate limit") {
        return Err("límite de la API de GitHub alcanzado".into());
    }
    Err(format!("error de la API de GitHub: {}", stderr.trim()))
}

fn render_via_curl(payload: &[u8]) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sS",
        "--max-time",
        CURL_TIMEOUT_SECS,
        "-X",
        "POST",
        "-H",
        "Accept: text/html",
        "-H",
        "Content-Type: application/json",
        "-A",
        "capy",
        "--data-binary",
        "@-",
        "-w",
        "\n%{http_code}",
        GITHUB_MARKDOWN_URL,
    ]);
    let out = run_with_stdin(&mut cmd, payload).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "se requiere «gh» o «curl» para la vista previa de GitHub".into()
        } else {
            format!("no se pudo ejecutar curl: {e}")
        }
    })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("no se pudo conectar con GitHub: {}", err.trim()));
    }
    parse_curl_markdown_response(&out.stdout)
}

/// Renders Markdown using GitHub's `POST /markdown` API (mode `gfm`).
/// Prefers authenticated `gh api` (5000 req/h) and falls back to unauthenticated `curl` (60 req/h).
pub fn render_markdown(text: &str, context: Option<&str>) -> Result<GithubMarkdown, String> {
    let payload = build_markdown_payload(text, context)?;
    if let Some(html) = render_via_gh(&payload)? {
        return Ok(GithubMarkdown { html, authenticated: true });
    }
    let html = render_via_curl(&payload)?;
    Ok(GithubMarkdown { html, authenticated: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gh_pr_list_json_and_keeps_its_field_names() {
        let raw = br#"[{"number":7,"title":"Fix","author":{"login":"octo","is_bot":false},"state":"OPEN","isDraft":true,
            "headRefName":"fix/x","baseRefName":"main","headRefOid":"aaa111","baseRefOid":"bbb222",
            "additions":12,"deletions":3,"changedFiles":2,"updatedAt":"2026-12-01T10:00:00Z","url":"https://github.com/o/r/pull/7"}]"#;
        let prs = parse_prs(raw).unwrap();
        assert_eq!(prs[0].author.login, "octo");
        assert!(prs[0].is_draft);
        assert_eq!(prs[0].base_ref_name, "main");
        assert_eq!(prs[0].changed_files, 2);
        let back = serde_json::to_value(&prs[0]).unwrap();
        assert_eq!(back["headRefName"], "fix/x");
        assert_eq!(back["baseRefName"], "main");
        assert_eq!(back["headRefOid"], "aaa111");
        assert_eq!(back["isDraft"], true);
        assert_eq!(back["author"]["login"], "octo");
        assert!(parse_prs(b"not json").is_err());
    }

    #[test]
    fn parses_unified_diff_files_and_extracts_file_sides() {
        let sample = "\
diff --git a/src/app.rs b/src/app.rs
index 111..222 100644
--- a/src/app.rs
+++ b/src/app.rs
@@ -1,3 +1,4 @@
 fn main() {
-    println!(\"old\");
+    println!(\"new\");
+    println!(\"extra\");
 }
diff --git a/old.txt b/new.txt
similarity index 90%
rename from old.txt
rename to new.txt
--- a/old.txt
+++ b/new.txt
@@ -1 +1 @@
-a
+b
diff --git a/img.png b/img.png
new file mode 100644
Binary files /dev/null and b/img.png differ
";
        let (files, truncated) = parse_unified_diff_files(sample, 10);
        assert!(!truncated);
        assert_eq!(files.len(), 3);
        assert_eq!(files[0].path, "src/app.rs");
        assert_eq!(files[0].status, 'M');
        assert_eq!(files[0].additions, Some(2));
        assert_eq!(files[0].deletions, Some(1));
        assert_eq!(files[1].path, "new.txt");
        assert_eq!(files[1].status, 'R');
        assert_eq!(files[1].orig.as_deref(), Some("old.txt"));
        assert_eq!(files[2].path, "img.png");
        assert_eq!(files[2].status, 'A');
        assert_eq!(files[2].additions, None);

        let d = extract_file_from_unified_diff(sample, "src/app.rs", None).unwrap();
        assert!(d.patch_only);
        assert!(!d.binary);
        assert_eq!(d.original, "fn main() {\n    println!(\"old\");\n}\n");
        assert_eq!(d.modified, "fn main() {\n    println!(\"new\");\n    println!(\"extra\");\n}\n");
        assert_eq!(d.hunks.len(), 1);
        assert_eq!(d.hunks[0].new_start, 1);

        let bin = extract_file_from_unified_diff(sample, "img.png", None).unwrap();
        assert!(bin.binary);
        assert!(bin.patch_only);

        let (capped, was_trunc) = parse_unified_diff_files(sample, 2);
        assert_eq!(capped.len(), 2);
        assert!(was_trunc);
    }

    #[test]
    fn parses_github_remote_urls_and_rejects_others() {
        assert_eq!(parse_github_repo("git@github.com:Joacohbc/capy.git").as_deref(), Some("Joacohbc/capy"));
        assert_eq!(parse_github_repo("https://github.com/Joacohbc/capy.git").as_deref(), Some("Joacohbc/capy"));
        assert_eq!(parse_github_repo("https://github.com/octo-org/my.repo/").as_deref(), Some("octo-org/my.repo"));
        assert_eq!(parse_github_repo("ssh://git@github.com/a/b.git").as_deref(), Some("a/b"));
        assert_eq!(parse_github_repo("https://gitlab.com/a/b.git"), None);
        assert_eq!(parse_github_repo("https://github.com/only-owner"), None);
        assert_eq!(parse_github_repo("https://github.com/a/b/extra"), None);
    }

    #[test]
    fn builds_markdown_payload_and_enforces_size_limit() {
        let bytes = build_markdown_payload("# hi", Some("o/r")).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["text"], "# hi");
        assert_eq!(v["mode"], "markdown");
        assert_eq!(v["context"], "o/r");

        let no_ctx = build_markdown_payload("plain", None).unwrap();
        let v2: serde_json::Value = serde_json::from_slice(&no_ctx).unwrap();
        assert!(v2.get("context").is_none());

        let too_big = "a".repeat(MAX_MARKDOWN_BYTES + 1);
        assert!(build_markdown_payload(&too_big, None).is_err());
    }

    #[test]
    fn parses_curl_markdown_responses() {
        assert_eq!(parse_curl_markdown_response(b"<p>hi</p>\n200").unwrap(), "<p>hi</p>");
        let rate = parse_curl_markdown_response(b"{\"message\":\"rate limit\"}\n403").unwrap_err();
        assert!(rate.contains("gh auth login"));
        let err500 = parse_curl_markdown_response(b"boom\n500").unwrap_err();
        assert!(err500.contains("500"));
        assert!(parse_curl_markdown_response(b"no-status").is_err());
    }
}
