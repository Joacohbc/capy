//! Environment hygiene for processes capy starts on the user's behalf.

/// Variables that identify a parent agent session rather than the user's environment. When capy
/// itself runs under an agent, they must not reach programs it starts.
pub fn is_inherited_agent_marker(key: &str) -> bool {
    key == "CLAUDECODE" || key == "AI_AGENT" || key.starts_with("CLAUDE_CODE_") || matches!(key, "CLAUDE_PID" | "CLAUDE_JOB_DIR" | "CLAUDE_EFFORT")
}

/// `cloudflared` reads its flags from `TUNNEL_*` too (`TUNNEL_FORCE_PROVISIONING_DNS` is
/// `--overwrite-dns`, `TUNNEL_TOKEN` runs another tunnel): only capy's argv may decide.
pub fn is_cloudflared_flag(key: &str) -> bool {
    key.starts_with("TUNNEL_")
}

/// Removes the `TUNNEL_*` variables when `program` is `cloudflared`.
pub fn scrub_tool_flags(program: &std::path::Path, cmd: &mut std::process::Command) {
    if program.file_name().is_some_and(|n| n == "cloudflared") {
        for (key, _) in std::env::vars_os() {
            if key.to_str().is_some_and(is_cloudflared_flag) {
                cmd.env_remove(&key);
            }
        }
    }
}

/// Removes the inherited agent markers from a command's environment.
pub fn scrub_agent_markers(cmd: &mut std::process::Command) {
    for (key, _) in std::env::vars_os() {
        if key.to_str().is_some_and(is_inherited_agent_marker) {
            cmd.env_remove(&key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloudflared_flags_from_the_environment_are_recognized() {
        assert!(is_cloudflared_flag("TUNNEL_FORCE_PROVISIONING_DNS"));
        assert!(is_cloudflared_flag("TUNNEL_TOKEN"));
        assert!(!is_cloudflared_flag("PATH"));
        assert!(!is_cloudflared_flag("MY_TUNNEL_X"));
    }
}
