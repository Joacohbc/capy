// Decides how one Space's layout syncs with the copy kept on the machine it runs on: its SSH host
// (D41) or this machine for local Spaces (D45), so every client of that machine resumes it.
// Pure: App.svelte does the I/O (`space_state_*`) and keeps `synced`, the last agreed copy.

import { holdRemotePanels, savedPanels } from "@/browser/webPanels.js";
import { panels } from "@/layout/model.js";
import { cleanSpace, mergeSpace, WORKSPACE_VERSION } from "@/layout/workspace.js";

/** Spaces whose layout also lives on their machine: every one (`host` null = this machine). */
export const hostedSpaces = (ws) => ws.spaces;

/**
 * The Spaces a client with no saved workspace starts with: those this machine already keeps
 * (opened by another client), instead of a fresh "main" of its own. `null`: none, start empty.
 */
export function adoptedWorkspace(storedList, home) {
  const found = missingSpaces({ spaces: [] }, null, storedList, home);
  if (!found.length) return null;
  return { found, ws: { version: WORKSPACE_VERSION, spaces: found.map((f) => f.space), activeSpace: found[0].space.id, closedTabs: [] } };
}

/** Spaces taken from one host at a time; the host side lists at most 256. */
export const MAX_IMPORTED_SPACES = 64;

/** What is written on the Space's machine. */
export const spaceJson = (space) => JSON.stringify(space, savedPanels(Boolean(space.host)));

/** The shared part of a Space: active tab, tab order and view toggles are each client's own. */
function layoutJson(space) {
  const { activeTab: _a, mru: _m, ui: _u, tabs, ...shared } = JSON.parse(spaceJson(space));
  // Floating panels are transient (never saved), so they are not a layout change either.
  return canonical({ ...shared, tabs: tabs.map(({ floats: _f, ...tab }) => tab) });
}

/** JSON with sorted keys, so two equal layouts compare equal whatever order built them. */
function canonical(value) {
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  if (value && typeof value === "object") {
    return `{${Object.keys(value).sort().filter((k) => value[k] !== undefined).map((k) => `${JSON.stringify(k)}:${canonical(value[k])}`).join(",")}}`;
  }
  return JSON.stringify(value) ?? "null";
}

function parseSpace(json, home) {
  try {
    return cleanSpace(JSON.parse(json), home);
  } catch {
    return null;
  }
}

/**
 * Reconciles `local` with `stored` (the host's `{ rev, json }`, or null) after connecting or
 * regaining focus. `synced` is `{ rev, json }` from the last agreement, or null.
 * Returns the Space to show and whether it must be written back to the host.
 */
export function reconcile({ local, stored, synced, keep, home, rescuedTitle }) {
  if (!stored) return { space: local, push: true };
  // Closed on another device. Unsaved edits here keep it alive (written back on top); else it goes.
  if (stored.deleted) {
    const unsaved = local.tabs.some((t) => panels(t.tree).some((p) => keep.has(p.id)));
    return unsaved ? { space: local, push: true } : { space: null, push: false };
  }
  const remote = parseSpace(stored.json, home);
  // The host's file must not move a Space elsewhere: a copy naming another id or host is ignored.
  if (!remote || remote.id !== local.id || (remote.host ?? null) !== (local.host ?? null)) return { space: local, push: true };
  if (synced && stored.rev === synced.rev && stored.json === synced.json) return { space: local, push: layoutJson(local) !== layoutJson(remote) };
  const base = synced ? parseSpace(synced.json, home) : null;
  const space = holdRemotePanels(mergeSpace(local, remote, base, keep, rescuedTitle), local, base);
  return { space, push: layoutJson(space) !== layoutJson(remote) };
}

/** Whether `space` has layout changes the host's last known copy (`synced.json`) lacks. */
export function layoutChanged(space, synced, home) {
  const known = synced ? parseSpace(synced.json, home) : null;
  return !known || layoutJson(space) !== layoutJson(known);
}

/** Spaces on `host` saved there by another client that this workspace does not have yet. */
export function missingSpaces(ws, host, storedList, home) {
  const known = new Set(ws.spaces.map((s) => s.id));
  return storedList
    .filter((st) => !known.has(st.id) && !st.deleted)
    .slice(0, MAX_IMPORTED_SPACES)
    .map((st) => ({ stored: st, space: parseSpace(st.json, home) }))
    .filter(({ stored, space }) => space && space.id === stored.id && (space.host ?? null) === (host ?? null))
    .map(({ stored, space }) => ({ stored, space: holdRemotePanels(space, null) }));
}
