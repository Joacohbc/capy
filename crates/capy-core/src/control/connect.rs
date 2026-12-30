//! `capy mcp install <agent>`: registers `capy mcp` with an agent through the agent's own command,
//! so capy never edits its configuration files.

use capy_agents::{catalog, Agent};
use std::path::Path;
use std::process::{Command, Stdio};

const CAPY: &str = "{capy}";

pub fn usage() -> String {
    let agents: String = catalog().iter().map(|a| format!("  {:<10} {}\n", a.id, a.label)).collect();
    format!(
        "usage: capy mcp                            serve the commands of capy ui over MCP (agents run this)\n       capy mcp install <agent> [--print]  connect an agent, for all your projects\n       capy mcp uninstall <agent>          disconnect it\n\nAgents:\n{agents}\n--print shows the command instead of running it. CLAUDE_CONFIG_DIR and CODEX_HOME are respected.\nRestart the agent afterwards."
    )
}

/// Runs `install` or `uninstall` (`args` after `mcp`) and returns what to tell the user.
pub fn run(args: &[String], capy: &Path) -> Result<String, String> {
    let print = args.iter().any(|a| a == "--print");
    let words: Vec<&str> = args.iter().map(String::as_str).filter(|a| *a != "--print").collect();
    let [action @ ("install" | "uninstall"), id] = words[..] else {
        return Err(usage());
    };
    let agent = capy_agents::find(id).ok_or_else(|| format!("unknown agent {id}\n\n{}", usage()))?;
    let capy = capy.to_str().filter(|path| !path.chars().any(char::is_control)).ok_or("capy is in a folder whose name cannot be used")?;
    let install = action == "install";
    let command = if install { Some(agent.mcp.add.as_slice()) } else { agent.mcp.remove.as_deref() };
    let command = command.map(|argv| with_path(argv, capy)).ok_or_else(|| by_hand(agent))?;
    if print {
        return Ok(command.iter().map(|word| quote(word)).collect::<Vec<_>>().join(" "));
    }
    if let (true, Some(remove)) = (install, &agent.mcp.remove) {
        // Some agents refuse to replace an entry; it may also be missing, which is fine.
        let _ = execute(&with_path(remove, capy));
    }
    execute(&command)?;
    Ok(match install {
        true => format!("{} is connected to capy; restart it to use the new tools", agent.label),
        false => format!("{} is no longer connected to capy", agent.label),
    })
}

fn by_hand(agent: &Agent) -> String {
    format!("{} has no command to remove an MCP server: delete «capy» from the MCP servers of its configuration", agent.label)
}

fn with_path(argv: &[String], capy: &str) -> Vec<String> {
    argv.iter().map(|word| if word == CAPY { capy.to_string() } else { word.clone() }).collect()
}

fn execute(argv: &[String]) -> Result<(), String> {
    let mut command = Command::new(&argv[0]);
    crate::env::scrub_agent_markers(&mut command);
    let output = command.args(&argv[1..]).stdin(Stdio::null()).output().map_err(|e| format!("could not run {}: {e}", argv[0]))?;
    if output.status.success() {
        return Ok(());
    }
    let (out, err) = (String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    Err(format!("{} failed: {}", argv.join(" "), format!("{out}\n{err}").trim()))
}

fn quote(word: &str) -> String {
    let plain = !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=".contains(c));
    if plain { word.into() } else { format!("'{}'", word.replace('\'', "'\\''")) }
}
