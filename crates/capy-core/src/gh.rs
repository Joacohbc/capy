//! GitHub CLI (`gh`) pull requests for the Git view: list and checkout, never prompting.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::git;

pub const PR_STATES: [&str; 4] = ["open", "closed", "merged", "all"];
const PR_FIELDS: &str = "number,title,author,state,isDraft,headRefName,baseRefName,headRefOid,baseRefOid,additions,deletions,changedFiles,updatedAt,url";
const PR_LIMIT: &str = "50";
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

const PR_INFO_FIELDS: &str = "number,author,createdAt,updatedAt,state,isDraft,reviewDecision,mergeStateStatus,commits,statusCheckRollup";

/// One commit of a pull request, as the Compare tab shows it (no e-mail addresses).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrCommit {
    pub oid: String,
    pub headline: String,
    pub author: String,
    pub date: String,
}

/// A CI check or commit status, normalized to `state`: `pending`, `success`, `failure`,
/// `skipped` or `neutral`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrCheck {
    pub name: String,
    pub workflow: String,
    pub state: String,
    pub url: String,
}

/// Details of one pull request for the Compare tab header.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrInfo {
    pub number: u32,
    pub author: String,
    pub created_at: String,
    pub updated_at: String,
    pub state: String,
    pub is_draft: bool,
    pub review_decision: String,
    pub merge_state: String,
    pub commit_count: u32,
    pub first_commit: Option<PrCommit>,
    pub last_commit: Option<PrCommit>,
    pub checks: Vec<PrCheck>,
}

fn json_str(v: &serde_json::Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or_default().to_string()
}

fn check_state(status: &str, conclusion: &str) -> &'static str {
    match (status.to_ascii_uppercase().as_str(), conclusion.to_ascii_uppercase().as_str()) {
        (_, "SUCCESS") => "success",
        (_, "FAILURE" | "TIMED_OUT" | "CANCELLED" | "ACTION_REQUIRED" | "STARTUP_FAILURE" | "ERROR") => "failure",
        (_, "SKIPPED") => "skipped",
        (_, "NEUTRAL" | "STALE") => "neutral",
        ("SUCCESS", _) => "success",
        ("FAILURE" | "ERROR", _) => "failure",
        _ => "pending",
    }
}

fn pr_commit(c: &serde_json::Value) -> PrCommit {
    let author = c
        .get("authors")
        .and_then(|a| a.as_array())
        .and_then(|a| a.first())
        .map(|a| {
            let name = json_str(a, "name");
            if name.is_empty() { json_str(a, "login") } else { name }
        })
        .unwrap_or_default();
    let date = Some(json_str(c, "committedDate")).filter(|d| !d.is_empty()).unwrap_or_else(|| json_str(c, "authoredDate"));
    PrCommit { oid: json_str(c, "oid"), headline: json_str(c, "messageHeadline"), author, date }
}

/// Parses `gh pr view --json` with `PR_INFO_FIELDS`. Check runs and legacy commit statuses are
/// both folded into `PrCheck`; a check re-run keeps only its latest entry per name.
pub fn parse_pr_info(json: &[u8]) -> Result<PrInfo, String> {
    let v: serde_json::Value = serde_json::from_slice(json).map_err(|e| format!("salida de gh inválida: {e}"))?;
    let commits = v.get("commits").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let mut checks: Vec<PrCheck> = Vec::new();
    for item in v.get("statusCheckRollup").and_then(|c| c.as_array()).into_iter().flatten() {
        let check = if item.get("__typename").and_then(|t| t.as_str()) == Some("StatusContext") {
            PrCheck { name: json_str(item, "context"), workflow: String::new(), state: check_state(&json_str(item, "state"), "").into(), url: json_str(item, "targetUrl") }
        } else {
            PrCheck {
                name: json_str(item, "name"),
                workflow: json_str(item, "workflowName"),
                state: check_state(&json_str(item, "status"), &json_str(item, "conclusion")).into(),
                url: json_str(item, "detailsUrl"),
            }
        };
        if let Some(prev) = checks.iter_mut().find(|c| c.name == check.name && c.workflow == check.workflow) {
            *prev = check;
        } else {
            checks.push(check);
        }
    }
    Ok(PrInfo {
        number: v.get("number").and_then(|n| n.as_u64()).unwrap_or(0) as u32,
        author: v.get("author").map(|a| json_str(a, "login")).unwrap_or_default(),
        created_at: json_str(&v, "createdAt"),
        updated_at: json_str(&v, "updatedAt"),
        state: json_str(&v, "state"),
        is_draft: v.get("isDraft").and_then(|d| d.as_bool()).unwrap_or(false),
        review_decision: json_str(&v, "reviewDecision"),
        merge_state: json_str(&v, "mergeStateStatus"),
        commit_count: commits.len() as u32,
        first_commit: commits.first().map(pr_commit),
        last_commit: commits.last().map(pr_commit),
        checks,
    })
}

/// Author, commits and CI checks of a pull request (`gh pr view`).
pub fn pr_info(root: &Path, number: u32) -> Result<PrInfo, String> {
    let out = gh(root).args(["pr", "view", &number.to_string(), "--json", PR_INFO_FIELDS]).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    parse_pr_info(&out.stdout)
}

/// Waiting for `git fetch` of a PR's commits; a slow network shows an error instead of a spinner.
pub const PR_FETCH_TIMEOUT: Duration = Duration::from_secs(90);

/// `owner/repo` of a pull request's web URL (`https://github.com/owner/repo/pull/7`).
pub fn pr_repo_from_url(url: &str) -> Option<String> {
    let (repo_url, number) = url.trim().rsplit_once("/pull/")?;
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    parse_github_repo(repo_url)
}

/// Remote to fetch a PR from: the one pointing at the PR's repository, else its HTTPS URL.
pub fn pr_fetch_source(remotes: &[(String, String)], repo: &str) -> String {
    remotes
        .iter()
        .find(|(_, url)| parse_github_repo(url).as_deref() == Some(repo))
        .map(|(name, _)| name.clone())
        .unwrap_or_else(|| format!("https://github.com/{repo}.git"))
}

/// Makes a PR's base and head commits available locally without touching branches, refs or the
/// working tree: if either is missing, `git fetch` brings `pull/<n>/head` and the base commit as
/// bare objects (`--no-write-fetch-head`). Everything else (files, diffs) then runs on local git.
pub fn ensure_pr_commits(root: &Path, number: u32, url: &str, base_oid: &str, head_oid: &str) -> Result<(), String> {
    let (base, head) = (base_oid.trim(), head_oid.trim());
    if base.is_empty() || head.is_empty() {
        return Err(format!("el PR #{number} no trae sus commits base y head"));
    }
    let mut refspecs = Vec::new();
    if !git::has_commit(root, head) {
        refspecs.push(format!("pull/{number}/head"));
    }
    if !git::has_commit(root, base) {
        refspecs.push(base.to_string());
    }
    if refspecs.is_empty() {
        return Ok(());
    }
    let repo = pr_repo_from_url(url).ok_or_else(|| format!("URL de PR no reconocida: {url}"))?;
    let source = pr_fetch_source(&git::remote_urls(root), &repo);
    git::fetch_objects(root, &source, &refspecs, PR_FETCH_TIMEOUT)?;
    if git::has_commit(root, base) && git::has_commit(root, head) {
        Ok(())
    } else {
        Err(format!("no se pudieron traer los commits del PR #{number} desde {source}"))
    }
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
    fn parses_pr_info_with_checks_commits_and_no_emails() {
        let json = br#"{
            "number": 7, "author": {"login": "ana"}, "createdAt": "2026-12-01T10:00:00Z", "updatedAt": "2026-12-02T10:00:00Z",
            "state": "OPEN", "isDraft": false, "reviewDecision": "REVIEW_REQUIRED", "mergeStateStatus": "BLOCKED",
            "commits": [
                {"oid": "a1", "messageHeadline": "first", "authoredDate": "2026-12-01T09:00:00Z", "committedDate": "2026-12-01T09:05:00Z",
                 "authors": [{"login": "ana", "name": "Ana B", "email": "ana@example.com"}]},
                {"oid": "b2", "messageHeadline": "second", "authoredDate": "2026-12-02T09:00:00Z", "committedDate": "",
                 "authors": [{"login": "bo", "name": "", "email": "bo@example.com"}]}
            ],
            "statusCheckRollup": [
                {"__typename": "CheckRun", "name": "test", "workflowName": "CI", "status": "COMPLETED", "conclusion": "FAILURE", "detailsUrl": "https://x/1"},
                {"__typename": "CheckRun", "name": "test", "workflowName": "CI", "status": "IN_PROGRESS", "conclusion": "", "detailsUrl": "https://x/2"},
                {"__typename": "CheckRun", "name": "lint", "workflowName": "CI", "status": "COMPLETED", "conclusion": "SUCCESS", "detailsUrl": ""},
                {"__typename": "CheckRun", "name": "deploy", "workflowName": "CD", "status": "COMPLETED", "conclusion": "SKIPPED", "detailsUrl": ""},
                {"__typename": "StatusContext", "context": "ci/legacy", "state": "PENDING", "targetUrl": "https://y"}
            ]
        }"#;
        let info = parse_pr_info(json).unwrap();
        assert_eq!((info.number, info.author.as_str(), info.commit_count), (7, "ana", 2));
        assert_eq!(info.review_decision, "REVIEW_REQUIRED");
        let first = info.first_commit.unwrap();
        assert_eq!((first.oid.as_str(), first.headline.as_str(), first.author.as_str(), first.date.as_str()), ("a1", "first", "Ana B", "2026-12-01T09:05:00Z"));
        let last = info.last_commit.unwrap();
        assert_eq!((last.author.as_str(), last.date.as_str()), ("bo", "2026-12-02T09:00:00Z"));
        let states: Vec<(&str, &str)> = info.checks.iter().map(|c| (c.name.as_str(), c.state.as_str())).collect();
        assert_eq!(states, vec![("test", "pending"), ("lint", "success"), ("deploy", "skipped"), ("ci/legacy", "pending")]);
        assert!(!String::from_utf8_lossy(&serde_json::to_vec(&parse_pr_info(json).unwrap()).unwrap()).contains("example.com"));
        assert!(parse_pr_info(b"{}").unwrap().checks.is_empty());
        assert!(parse_pr_info(b"nope").is_err());
    }

    #[test]
    fn resolves_the_remote_to_fetch_a_pr_from() {
        assert_eq!(pr_repo_from_url("https://github.com/Joacohbc/capy/pull/12").as_deref(), Some("Joacohbc/capy"));
        assert_eq!(pr_repo_from_url("https://github.com/Joacohbc/capy/issues/12"), None);
        assert_eq!(pr_repo_from_url("https://evil.example/Joacohbc/capy/pull/12"), None);
        assert_eq!(pr_repo_from_url("https://github.com/a/b/pull/12x"), None);
        let remotes = vec![
            ("fork".to_string(), "git@github.com:me/capy.git".to_string()),
            ("upstream".to_string(), "https://github.com/Joacohbc/capy".to_string()),
        ];
        assert_eq!(pr_fetch_source(&remotes, "Joacohbc/capy"), "upstream");
        assert_eq!(pr_fetch_source(&remotes, "other/repo"), "https://github.com/other/repo.git");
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
