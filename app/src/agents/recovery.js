// Pure helpers to build safe argv arrays for resuming saved coding-agent sessions.

import { CATALOG } from "@/agents/catalog.js";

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
  const spec = CATALOG.find((entry) => entry.id === agent);
  if (!spec) return null;
  if (id) return spec.resume.id.map((token) => (token === "{id}" ? id : token));
  return [...spec.resume.last];
}

const MAX_PATH_LENGTH = 4095;

/** An absolute folder without `..` or control characters, which could act on the terminal it is typed into. */
function cleanConfigDir(dir) {
  if (typeof dir !== "string" || !dir.startsWith("/") || dir.length > MAX_PATH_LENGTH) return null;
  return /\p{Cc}/u.test(dir) || dir.split("/").includes("..") ? null : dir;
}

const shellQuote = (text) => `'${text.replaceAll("'", "'\\''")}'`;

const SHELL_SAFE_TOKEN = /^[A-Za-z0-9_][A-Za-z0-9_.-]*$|^--[a-z][a-z-]*$/;

/**
 * The resume command as a line to type into the user's own shell, so the agent gets the
 * environment their shell profile builds (PATH from nvm/pnpm, etc.) instead of the daemon's.
 * Returns `null` when the agent has no resume command or a token is not shell-safe. `configDir`
 * is the folder the agent ran with, when it was not its default one.
 */
export function resumeCommand(agent, conversationId = null, configDir = null) {
  const argv = resumeArgv(agent, conversationId);
  if (!argv || !argv.every((token) => SHELL_SAFE_TOKEN.test(token))) return null;
  const variable = CATALOG.find((entry) => entry.id === agent).config?.env;
  const dir = variable ? cleanConfigDir(configDir) : null;
  return [...(dir ? ["env", `${variable}=${shellQuote(dir)}`] : []), ...argv].join(" ");
}
