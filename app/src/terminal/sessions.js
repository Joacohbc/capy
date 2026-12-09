/**
 * Terminals that live in capyd but have no panel in this client's layout: opened by another
 * client (the desktop next to a browser, another window) or left running when a panel closed
 * without killing them. Pure, so the palette and the agent list share it.
 */

import { panels } from "@/layout/model.js";

/** Session ids with a panel, per host (`null` for this machine). */
export function sessionsInLayout(ws) {
  const out = new Map();
  for (const space of ws?.spaces ?? []) {
    const host = space.host ?? null;
    if (!out.has(host)) out.set(host, new Set());
    for (const tab of space.tabs) {
      for (const p of panels(tab.tree)) if (p.kind === "terminal" && p.state.sessionId != null) out.get(host).add(p.state.sessionId);
    }
  }
  return out;
}

/** Live sessions of `host` without a panel here: agents first, then the most recent. */
export function detachedSessions(sessions, ws, host = null) {
  const shown = sessionsInLayout(ws).get(host ?? null) ?? new Set();
  return (sessions ?? [])
    .filter((s) => s.alive && !shown.has(s.id))
    .sort((a, b) => Number(!!b.agent) - Number(!!a.agent) || (b.started_unix ?? 0) - (a.started_unix ?? 0));
}

/** What a session runs, for a list: its agent, else its title or program. */
export function sessionName(s) {
  const program = s.argv?.[0]?.split("/").pop();
  return s.agent ?? s.title ?? program ?? "shell";
}

/**
 * Agents (from `agentStates`, keyed `host:id`) whose terminal has no panel here, as entries of
 * the agent list. `spaceFor(host)` is the Space it would open in (`null`: none can, skip it).
 */
export function detachedAgents(agentStates, ws, spaceFor) {
  const shown = sessionsInLayout(ws);
  const out = [];
  for (const [key, a] of Object.entries(agentStates ?? {})) {
    if (!a?.agent) continue;
    const cut = key.lastIndexOf(":");
    const host = key.slice(0, cut) === "local" ? null : key.slice(0, cut);
    const sessionId = Number(key.slice(cut + 1));
    if (!Number.isFinite(sessionId) || shown.get(host)?.has(sessionId)) continue;
    const space = spaceFor(host);
    if (space) out.push({ key, sessionId, host, spaceId: space.id, agent: a.agent, state: a.state, detached: true });
  }
  return out;
}
