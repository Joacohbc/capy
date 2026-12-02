// Pure helpers to build safe argv arrays for resuming saved coding-agent sessions.

const SAFE_ID = /^[A-Za-z0-9_][A-Za-z0-9_-]{0,127}$/;

export function cleanConversationId(id) {
  if (typeof id !== "string") return null;
  const trimmed = id.trim();
  return SAFE_ID.test(trimmed) ? trimmed : null;
}

export function shortConversationId(id) {
  const clean = cleanConversationId(id);
  if (!clean) return null;
  return clean.length > 10 ? `${clean.slice(0, 8)}…` : clean;
}

/**
 * Returns the argv array to resume `agent` (never a shell string), or `null` if the agent
 * has no known resume command.
 */
export function resumeArgv(agent, conversationId = null) {
  const id = cleanConversationId(conversationId);
  switch (agent) {
    case "claude":
      return id ? ["claude", "--resume", id] : ["claude", "--continue"];
    case "agy":
      return id ? ["agy", "--conversation", id] : ["agy", "--continue"];
    case "codex":
      return id ? ["codex", "resume", id] : ["codex", "resume", "--last"];
    case "opencode":
      return id ? ["opencode", "--session", id] : ["opencode", "--continue"];
    case "aider":
      return ["aider", "--restore-chat-history"];
    default:
      return null;
  }
}
