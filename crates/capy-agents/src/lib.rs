//! Shared catalogue of supported coding agents, read from `assets/agents/*.json`.

mod conversation;
mod rules;

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

pub use conversation::{
    claude_project_name, clean_conversation_id, custom_config_dir, extract_from_cmdline, find_conversation,
    match_flag_value, modified_unix, AgentProcess, Conversation, Source,
};
pub use rules::{Condition, Region, Rule, RuleSet, RuleState, MAX_CONDITION_DEPTH, MAX_PATTERN_LEN, MAX_RULES};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Agent {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub matches: Vec<String>,
    pub prompts: Vec<String>,
    pub resume: Resume,
    pub session_env: String,
    pub inherited_env: Vec<String>,
    pub config: Option<AgentConfig>,
    pub mcp: McpCommands,
    pub files: AgentFolders,
    /// Date the rules were last checked against real screens.
    pub rules_version: String,
    pub rules: Vec<Rule>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resume {
    pub id: Vec<String>,
    pub last: Vec<String>,
}

/// How the agent registers an MCP server for all projects; `{capy}` is capy's own program.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpCommands {
    pub add: Vec<String>,
    /// `None` when the agent has no command for it.
    pub remove: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentConfig {
    pub env: String,
    pub home: String,
}

/// Where the agent reads skills and subagents, as its own documentation says: relative to the folder of the
/// project, and to the home of the user.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentFolders {
    pub skills: Folders,
    pub agents: SubagentFolders,
    /// Skills that come with the agent, in the home.
    pub bundled_skills: Vec<String>,
    /// The list of its installed plugins, in the home.
    pub plugins: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folders {
    pub project: Vec<String>,
    pub home: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubagentFolders {
    pub project: Vec<String>,
    pub home: Vec<String>,
    pub format: SubagentFormat,
    /// Whether it also looks in the folders inside.
    pub nested: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubagentFormat {
    Markdown,
    Toml,
}

static CATALOG: OnceLock<Vec<Agent>> = OnceLock::new();

const RAW: [(&str, &str); 4] = [
    ("claude", include_str!("../../../assets/agents/claude.json")),
    ("codex", include_str!("../../../assets/agents/codex.json")),
    ("agy", include_str!("../../../assets/agents/agy.json")),
    ("opencode", include_str!("../../../assets/agents/opencode.json")),
];

fn parse(json: &str) -> Result<Agent, serde_json::Error> {
    serde_json::from_str(json)
}

pub fn catalog() -> &'static [Agent] {
    CATALOG.get_or_init(|| {
        RAW.iter()
            .map(|(id, json)| parse(json).unwrap_or_else(|e| panic!("invalid agent catalogue {id}.json: {e}")))
            .collect()
    })
}

pub fn find(id: &str) -> Option<&'static Agent> {
    catalog().iter().find(|agent| agent.id == id)
}

pub fn is_inherited_agent_marker(key: &str) -> bool {
    catalog().iter().flat_map(|agent| &agent.inherited_env).any(|marker| match marker.strip_suffix('*') {
        Some(prefix) => key.starts_with(prefix),
        None => key == marker,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_lists_the_four_supported_agents_in_order() {
        let ids: Vec<&str> = catalog().iter().map(|agent| agent.id.as_str()).collect();
        assert_eq!(ids, ["claude", "codex", "agy", "opencode"]);
        assert_eq!(find("agy").map(|agent| agent.label.as_str()), Some("Antigravity"));
        assert!(find("gemini").is_none());
    }

    #[test]
    fn invalid_catalogue_entries_are_rejected() {
        let raw = include_str!("../../../assets/agents/claude.json");
        let with_unknown = raw.replacen('{', "{\n  \"unknown\": true,", 1);
        assert!(parse(&with_unknown).is_err());

        let mut missing: serde_json::Value = serde_json::from_str(raw).unwrap();
        missing.as_object_mut().unwrap().remove("label");
        assert!(parse(&missing.to_string()).is_err());
    }

    #[test]
    fn inherited_agent_markers_are_removed_and_user_settings_are_kept() {
        for key in [
            "CLAUDECODE",
            "CLAUDE_CODE_SESSION_ID",
            "AI_AGENT",
            "CODEX_THREAD_ID",
            "OPENCODE_SESSION_ID",
            "ANTIGRAVITY_CONVERSATION_ID",
        ] {
            assert!(is_inherited_agent_marker(key), "{key}");
        }
        for key in ["ANTHROPIC_API_KEY", "CLAUDE_CONFIG_DIR", "CODEX_HOME", "PATH", "HOME"] {
            assert!(!is_inherited_agent_marker(key), "{key}");
        }
    }
}
