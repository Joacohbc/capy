use super::{arguments, resolve, AgentProcess, Conversation};

pub(crate) fn find(process: &AgentProcess) -> Option<Conversation> {
    resolve(&[&|| arguments("opencode", process)])
}
