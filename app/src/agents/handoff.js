/**
 * Continuing an agent's work in another Space of the same machine (D44), as pure decisions the
 * modal and App use. The agent resumes its own conversation there; work never moves between
 * machines (agents keep their history on the machine they ran on).
 */

import { cleanConversationId, resumeCommand } from "@/agents/recovery.js";

const sameHost = (a, b) => (a || null) === (b || null);

/** Spaces of the same machine the work can continue in, all starting in the agent's folder. */
export function handoffTargets(spaces, from) {
  return spaces
    .filter((s) => s.id !== from.spaceId && sameHost(s.host, from.host))
    .map((s) => ({ id: s.id, name: s.name, host: s.host ?? null, cwd: from.cwd }));
}

/** The resume line to type, or `null` when the agent has no resume command. */
export function handoffLine(agent, conversationId, configDir = null) {
  return resumeCommand(agent, cleanConversationId(conversationId), configDir);
}
