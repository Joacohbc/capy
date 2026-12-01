//! Environment hygiene for processes capy starts on the user's behalf.

/// Variables that identify a parent agent session rather than the user's environment. When capy
/// itself runs under an agent, they must not reach programs it starts.
pub fn is_inherited_agent_marker(key: &str) -> bool {
    key == "CLAUDECODE" || key == "AI_AGENT" || key.starts_with("CLAUDE_CODE_") || matches!(key, "CLAUDE_PID" | "CLAUDE_JOB_DIR" | "CLAUDE_EFFORT")
}

/// Removes the inherited agent markers from a command's environment.
pub fn scrub_agent_markers(cmd: &mut std::process::Command) {
    for (key, _) in std::env::vars_os() {
        if key.to_str().is_some_and(is_inherited_agent_marker) {
            cmd.env_remove(&key);
        }
    }
}
