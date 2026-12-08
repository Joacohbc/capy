/**
 * Handing an agent's work to another Space (D44), as pure decisions the modal and App use.
 * On the same machine the agent resumes its own conversation; on another one its history is not
 * there, so a context package written on the destination stands in for it.
 */

import { cleanConversationId, resumeCommand } from "@/agents/recovery.js";

/** Agents that start an interactive session with a first prompt: the flags that go before it. */
const PROMPT_ARG = { claude: [], codex: [], gemini: ["-i"] };
const PACKAGE_PATH = /^\/tmp\/capy-prompts\/[A-Za-z0-9-]+\/prompt\.md$/;

const sameHost = (a, b) => (a || null) === (b || null);

/** Spaces the work can move to: every other one, with where the agent would start there. */
export function handoffTargets(spaces, from) {
  return spaces
    .filter((s) => s.id !== from.spaceId)
    .map((s) => ({ id: s.id, name: s.name, host: s.host ?? null, cwd: sameHost(s.host, from.host) ? from.cwd : s.cwd }));
}

/**
 * `resume` (same host, the agent can resume) with the line to type, or `package` with why:
 * `crossHost` (its history is not there) or `noResume` (the agent has no resume command).
 */
export function handoffPlan({ agent, conversationId, fromHost, toHost }) {
  if (!sameHost(fromHost, toHost)) return { mode: "package", reason: "crossHost" };
  const line = resumeCommand(agent, cleanConversationId(conversationId));
  return line ? { mode: "resume", line } : { mode: "package", reason: "noResume" };
}

/**
 * The line typed (never run) in the destination terminal after writing the package: the agent
 * started with `prompt` when it takes one, otherwise the prompt as a shell comment to copy.
 * `null` for a path that is not a package capy wrote.
 */
export function packageLine(agent, mdPath, prompt) {
  if (!PACKAGE_PATH.test(mdPath ?? "")) return null;
  const text = String(prompt).replaceAll("{path}", mdPath).replace(/['\r\n]/g, " ").trim();
  const flags = Object.hasOwn(PROMPT_ARG, agent) ? PROMPT_ARG[agent] : null;
  return flags ? [agent, ...flags, `'${text}'`].join(" ") : `# ${text}`;
}
