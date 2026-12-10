// The new-tab menu: which agents it offers and the command that starts each one.

export const MAX_USED_AGENTS = 12;

/** Key of the machine an agent ran on in `ui.agentsUsed`: "" for this one, the SSH host otherwise. */
export const machineKey = (host) => host ?? "";

/** The line typed into a new shell to start an agent: its `command`, or the first process name it is detected by. */
export const launchCommand = (agent) => agent.command ?? agent.matches?.[0] ?? agent.name;

/** The program the command starts (its first word), checked with `programs_installed` on the machine. */
export const launchProgram = (agent) => launchCommand(agent).trim().split(/\s+/)[0];

/** Distinct programs to look up for a list of agents. */
export const launchPrograms = (agents) => [...new Set(agents.filter((a) => a.launch !== false).map(launchProgram))];

/**
 * Agents to offer, split in two: `used`, the ones seen on this machine (most recent first), and `more`, the
 * rest in configuration order. An agent with `launch: false` is never offered (it is still detected), nor one
 * whose program is not in `installed` (the names found on the machine; `null` while unknown offers all).
 */
export function launchMenu(agents, used = [], installed = null) {
  if (!Array.isArray(used)) used = [];
  const found = Array.isArray(installed) ? new Set(installed) : null;
  const offered = agents.filter((a) => a.launch !== false && (!found || found.has(launchProgram(a))));
  const byName = new Map(offered.map((a) => [a.name, a]));
  const first = used.filter((name, i) => byName.has(name) && used.indexOf(name) === i).map((name) => byName.get(name));
  const seen = new Set(first.map((a) => a.name));
  return { used: first, more: offered.filter((a) => !seen.has(a.name)) };
}

/** `ui.agentsUsed` with `name` first for `host`, capped; the same object when nothing changes (no write). */
export function recordAgentUse(agentsUsed, host, name, max = MAX_USED_AGENTS) {
  const key = machineKey(host);
  const list = Array.isArray(agentsUsed?.[key]) ? agentsUsed[key] : [];
  if (!name || list[0] === name) return agentsUsed ?? {};
  return { ...agentsUsed, [key]: [name, ...list.filter((n) => n !== name)].slice(0, max) };
}
