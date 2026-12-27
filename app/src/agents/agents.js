// Agent configuration (agents.json) and the notification policy for agent state changes.

import { t, tn } from "@/lib/i18n.js";

export const DEFAULT_AGENTS = [
  { name: "claude", matches: ["claude"], prompts: ["Do you want to proceed?", "Do you want to make this edit"], icon: "claude" },
  { name: "codex", matches: ["codex"], prompts: [], icon: "robot" },
  { name: "agy", matches: ["agy", "antigravity"], prompts: [], icon: "antigravity" },
  { name: "gemini", matches: ["gemini"], prompts: [], icon: "gemini-ai" },
  { name: "opencode", matches: ["opencode"], prompts: [], icon: "opencode" },
  { name: "copilot", matches: ["copilot"], prompts: [], icon: "copilot" },
  { name: "cursor", matches: ["cursor-agent"], prompts: [], icon: "cursor" },
  { name: "cline", matches: ["cline"], prompts: [], icon: "cline" },
  { name: "aider", matches: ["aider"], prompts: [], icon: "robot" },
];

const ICON_NAME = /^[a-z0-9][a-z0-9_-]*$/;
export const FALLBACK_AGENT_ICON = "robot";

/** Icon URL for an agent: its `icon` (a Material Icon Theme name) or the generic robot. */
export function agentIconUrl(agents, name) {
  const icon = agents.find((a) => a.name === name)?.icon;
  return `/icons/${icon && ICON_NAME.test(icon) ? icon : FALLBACK_AGENT_ICON}.svg`;
}

/** The daemon only needs detection data; UI-only fields stay out of the protocol. */
export const toSpecs = (agents) => agents.map(({ name, matches, prompts }) => ({ name, matches, prompts }));

export const NOTIFY_INTERVAL_MS = 30_000;

const strings = (v) => (Array.isArray(v) ? v.filter((x) => typeof x === "string" && x) : []);

/**
 * `agents.json` extends the defaults: `{ "agents": [{ "name", "matches"?, "prompts"?, "icon"?, "command"?, "launch"? }] }`
 * (or the bare array). An entry with a default's name replaces it; `"disabled": true` removes it. `command` is
 * what the new-tab menu types to start it and `"launch": false` keeps it out of that menu.
 */
export function parseAgents(json) {
  const list = Array.isArray(json) ? json : Array.isArray(json?.agents) ? json.agents : [];
  const byName = new Map(DEFAULT_AGENTS.map((a) => [a.name, a]));
  for (const entry of list) {
    if (typeof entry?.name !== "string" || !entry.name) continue;
    if (entry.disabled) { byName.delete(entry.name); continue; }
    const matches = strings(entry.matches);
    const icon = typeof entry.icon === "string" && ICON_NAME.test(entry.icon) ? entry.icon : byName.get(entry.name)?.icon;
    const base = byName.get(entry.name);
    const command = typeof entry.command === "string" && entry.command.trim() ? entry.command.trim() : base?.command;
    const launch = typeof entry.launch === "boolean" ? entry.launch : base?.launch;
    byName.set(entry.name, { name: entry.name, matches: matches.length ? matches : [entry.name], prompts: strings(entry.prompts), icon, ...(command ? { command } : {}), ...(launch === false ? { launch } : {}) });
  }
  return [...byName.values()];
}

export const normalizeState = (state) => String(state ?? "Idle").toLowerCase();

/** Notify when an agent starts waiting or finishes its turn while out of sight. */
export function shouldNotify({ prev, next, visible, focused, lastAt = 0, now }) {
  if ((next !== "waiting" && next !== "done") || prev === next) return false;
  if (visible && focused) return false;
  return now - lastAt >= NOTIFY_INTERVAL_MS;
}

/** Confirmation shown before closing terminals where `names` (one per agent) still run; `null` when none does. */
export function closeAgentsPrompt(names) {
  if (!names.length) return null;
  return {
    message: tn(names.length, "¿Cerrar con {agent} en ejecución?", "¿Cerrar con {n} agentes en ejecución?", { agent: names[0] }),
    detail: names.length > 1 ? names.join("\n") : t("Se cierra la terminal y se detiene el agente."),
  };
}

const URGENCY = { waiting: 3, working: 2, done: 1, idle: 0 };

/** Most urgent state among a set of agent states, for tab dots. */
export function mostUrgent(states) {
  let best = null;
  for (const s of states) if (s && s !== "idle" && (!best || URGENCY[s] > URGENCY[best])) best = s;
  return best;
}
