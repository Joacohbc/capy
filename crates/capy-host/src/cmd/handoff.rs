//! Continuing an agent's work in another Space of the same machine (D44): the summary the modal
//! shows before the agent resumes its conversation there.

use capy_core::handoff::Summary;

use crate::state::HostState;

/// What the work in `cwd` (on `host`) leaves behind: branch, uncommitted files, commits on no remote.
pub fn handoff_summary(st: &HostState, host: Option<String>, cwd: String) -> Result<Summary, String> {
    st.workspaces.run(host, move |w| w.handoff_summary(cwd))
}
