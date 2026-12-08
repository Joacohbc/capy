//! Handing an agent's work to another Space (D44). Across hosts only a context package travels:
//! agents keep their conversation on the machine they ran on.

use capy_core::handoff::{self, Origin, Summary};
use capy_rpc::ops::Exported;

use crate::state::HostState;

/// What the work in `cwd` (on `host`) would leave behind: branch, uncommitted files, commits on
/// no remote. Without the patch: the modal only shows it.
pub fn handoff_summary(st: &HostState, host: Option<String>, cwd: String) -> Result<Summary, String> {
    st.workspaces.run(host, move |w| w.handoff_summary(cwd, false))
}

/// Writes the context package where agents on `to` read prompts (`/tmp/capy-prompts`, `0700`),
/// built from the repository on `from`. Nothing on `from` changes.
#[allow(clippy::too_many_arguments)]
pub fn handoff_export(
    st: &HostState,
    from: Option<String>,
    to: Option<String>,
    cwd: String,
    agent: String,
    conversation_id: Option<String>,
    patch: bool,
    note: String,
) -> Result<Exported, String> {
    if !plain_token(&agent) {
        return Err("agente inválido".into());
    }
    let conversation_id = conversation_id.filter(|id| plain_token(id));
    let summary = st.workspaces.run(from.clone(), {
        let cwd = cwd.clone();
        move |w| w.handoff_summary(cwd, patch)
    })?;
    let host = from.as_deref().filter(|h| !h.is_empty()).unwrap_or("local");
    let markdown = handoff::render(&Origin { agent: &agent, conversation_id: conversation_id.as_deref(), host, cwd: &cwd, note: &note }, &summary);
    let exported = st.workspaces.run(to, move |w| w.export_prompt("handoff".into(), markdown, Vec::new()))?;
    // Only where it is: the package (maybe a patch with secrets) does not travel back to the UI.
    Ok(Exported { markdown: String::new(), ..exported })
}

/// Agent names and conversation ids as the UI builds commands from them (`recovery.js`).
fn plain_token(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}
