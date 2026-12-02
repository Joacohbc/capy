//! GitHub CLI (`gh`) pull requests for the Git view: list and checkout, never prompting.

use std::path::Path;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

pub const PR_STATES: [&str; 4] = ["open", "closed", "merged", "all"];
const PR_FIELDS: &str = "number,title,author,state,isDraft,headRefName,updatedAt,url";
const PR_LIMIT: &str = "50";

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gh_pr_list_json_and_keeps_its_field_names() {
        let raw = br#"[{"number":7,"title":"Fix","author":{"login":"octo","is_bot":false},"state":"OPEN","isDraft":true,
            "headRefName":"fix/x","updatedAt":"2026-12-01T10:00:00Z","url":"https://github.com/o/r/pull/7"}]"#;
        let prs = parse_prs(raw).unwrap();
        assert_eq!(prs[0].author.login, "octo");
        assert!(prs[0].is_draft);
        let back = serde_json::to_value(&prs[0]).unwrap();
        assert_eq!(back["headRefName"], "fix/x");
        assert_eq!(back["isDraft"], true);
        assert_eq!(back["author"]["login"], "octo");
        assert!(parse_prs(b"not json").is_err());
    }
}
