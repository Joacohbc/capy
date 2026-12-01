// Agent configuration (agents.json) and the notification policy for agent state changes.

export const DEFAULT_AGENTS = [
  { name: "claude", matches: ["claude"], prompts: ["Do you want to proceed?", "Do you want to make this edit"] },
  { name: "codex", matches: ["codex"], prompts: [] },
  { name: "agy", matches: ["agy", "antigravity"], prompts: [] },
  { name: "gemini", matches: ["gemini"], prompts: [] },
  { name: "opencode", matches: ["opencode"], prompts: [] },
  { name: "aider", matches: ["aider"], prompts: [] },
];

export const NOTIFY_INTERVAL_MS = 30_000;

const strings = (v) => (Array.isArray(v) ? v.filter((x) => typeof x === "string" && x) : []);

/**
 * `agents.json` extends the defaults: `{ "agents": [{ "name", "matches"?, "prompts"? }] }` (or the
 * bare array). An entry with a default's name replaces it; `"disabled": true` removes it.
 */
export function parseAgents(json) {
  const list = Array.isArray(json) ? json : Array.isArray(json?.agents) ? json.agents : [];
  const byName = new Map(DEFAULT_AGENTS.map((a) => [a.name, a]));
  for (const entry of list) {
    if (typeof entry?.name !== "string" || !entry.name) continue;
    if (entry.disabled) { byName.delete(entry.name); continue; }
    const matches = strings(entry.matches);
    byName.set(entry.name, { name: entry.name, matches: matches.length ? matches : [entry.name], prompts: strings(entry.prompts) });
  }
  return [...byName.values()];
}

export const normalizeState = (state) => String(state ?? "Idle").toLowerCase();

/** Notify when an agent starts waiting while its panel is hidden or the window is unfocused. */
export function shouldNotify({ prev, next, visible, focused, lastAt = 0, now }) {
  if (next !== "waiting" || prev === "waiting") return false;
  if (visible && focused) return false;
  return now - lastAt >= NOTIFY_INTERVAL_MS;
}

const URGENCY = { waiting: 3, working: 2, done: 1, idle: 0 };

/** Most urgent state among a set of agent states, for tab dots. */
export function mostUrgent(states) {
  let best = null;
  for (const s of states) if (s && s !== "idle" && (!best || URGENCY[s] > URGENCY[best])) best = s;
  return best;
}
