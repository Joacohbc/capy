// `capy ui …` and the MCP tools on the window's side: a request from `ui.sock`
// (`capy_core::control`) and what the window shows → the answer and what must change. Pure: App.svelte
// applies `ws` and `notice`. Answers are read in a terminal by people and agents, like the
// command line's own text, so they are in English and do not go through t().

import { panel as makePanel, panels, replacePanel } from "@/layout/model.js";
import * as W from "@/layout/workspace.js";

const ok = (message, data = null, change = {}) => ({ reply: { ok: true, message, data }, ...change });
const fail = (message) => ({ reply: { ok: false, message, data: null } });

const isLocal = (space) => !space.host;
const holds = (folder, path) => path === folder || path.startsWith(folder.endsWith("/") ? folder : `${folder}/`);

/** The terminal panel of a local session, with its tab and Space. */
function placeOf(ws, session) {
  if (session == null) return null;
  for (const space of ws.spaces.filter(isLocal)) {
    for (const tab of space.tabs) {
      const panel = panels(tab.tree).find((p) => p.kind === "terminal" && p.state.sessionId === session);
      if (panel) return { space, tab, panel };
    }
  }
  return null;
}

function namedSpace(ws, name) {
  const byId = ws.spaces.find((s) => s.id === name);
  if (byId) return { space: byId };
  const named = ws.spaces.filter((s) => s.name.toLowerCase() === name.toLowerCase());
  if (named.length === 1) return { space: named[0] };
  return { error: named.length ? `several Spaces are called «${name}»; use its id (capy ui spaces)` : `no Space is called «${name}»` };
}

/**
 * Where a request acts → `{ space, tab?, panel? }` or `{ error }`: the Space it names, else the one
 * of its terminal, else the local Space with the deepest folder around the caller's.
 */
export function resolveCaller(ws, { session = null, space = null, cwd = null }) {
  const place = placeOf(ws, session);
  if (space) {
    const named = namedSpace(ws, space);
    return named.error || named.space.id !== place?.space.id ? named : place;
  }
  if (place) return place;
  const around = cwd ? ws.spaces.filter((s) => isLocal(s) && holds(s.cwd, cwd)) : [];
  const depth = Math.max(...around.map((s) => s.cwd.length));
  const deepest = around.filter((s) => s.cwd.length === depth);
  if (deepest.length === 1) return { space: deepest[0] };
  return { error: `cannot tell which Space this is for: pass --space <name> (${ws.spaces.map((s) => s.name).join(", ")})` };
}

const isShown = (ws, tab) => W.activeTab(ws)?.id === tab.id;

/**
 * Shows `panel` in a tab of the caller's Space without selecting it. The tab the same caller got
 * before is used again, unless the user is on it, added to it or has unsaved changes in it.
 */
function showBehind(context, caller, panel, title) {
  const { ws, request, shown = {}, isUnsaved = () => false } = context;
  const key = `${request.session ?? request.cwd ?? ""}@${caller.space.id}`;
  const previous = caller.space.tabs.find((t) => t.id === shown[key]);
  const [only, ...others] = previous ? panels(previous.tree) : [];
  if (only && !others.length && !isShown(ws, previous) && !isUnsaved(only)) {
    const tab = { ...previous, title, tree: replacePanel(previous.tree, only.id, panel), focus: panel.id, zoom: false };
    return { ws: W.updateTabById(ws, tab.id, () => tab), tabId: tab.id, shown, replaced: only.id };
  }
  const tab = { ...W.newTab(caller.space.cwd), title, tree: panel, focus: panel.id };
  return { ws: W.addTabBehind(ws, caller.space.id, tab, caller.tab?.id), tabId: tab.id, shown: { ...shown, [key]: tab.id } };
}

function status({ ws, request: { version } }, caller) {
  const { space, tab = null, panel = null } = caller;
  const data = {
    version,
    space: { id: space.id, name: space.name, folder: space.cwd, active: ws.activeSpace === space.id },
    tab: tab && { id: tab.id, title: tab.title },
    terminal: panel?.state.sessionId ?? null,
  };
  const where = panel ? `terminal ${data.terminal}` : "outside of a capy terminal";
  return ok(`capy ${version}\nSpace: ${space.name} (${space.cwd})\n${where}`, data);
}

/** A panel of the Space that already shows the file, and its tab. */
function openedFile(space, kind, path) {
  for (const tab of space.tabs) {
    const panel = panels(tab.tree).find((p) => p.kind === kind && p.state.path === path);
    if (panel) return { tab, panel };
  }
  return null;
}

function open(context, caller) {
  const { ws, request, viewerFor, previewFor } = context;
  if (!isLocal(caller.space)) return fail("that Space is on another machine; only files of this one can be opened");
  const { path, line = null, column = 1, preview = false } = request.args;
  const viewer = preview ? previewFor(path) : line ? null : viewerFor(path);
  if (preview && !viewer) return fail("this kind of file has no preview");
  const kind = viewer ?? "editor";
  const goto = line && kind === "editor" ? { line, col: column } : null;
  const name = path.split("/").pop();
  const where = `${name}${goto ? `:${line}` : ""}`;
  const done = (tabId, message, change) => ok(message, { space: caller.space.id, tab: tabId, path, viewer: kind }, change);

  const already = openedFile(caller.space, kind, path);
  if (!already) {
    const { tabId, ...change } = showBehind(context, caller, makePanel(kind, kind === "editor" ? { path, goto } : { path }), name);
    return done(tabId, `${where} opened in the background`, { ...change, notice: { kind: "file", text: where, tabId } });
  }
  const { tab, panel } = already;
  if (isShown(ws, tab)) {
    // Never move the cursor of the editor the user is in.
    const reveal = goto && panel.id !== tab.focus ? { panelId: panel.id, ...goto } : null;
    return done(tab.id, `${where} is already in view`, { reveal, notice: { kind: "file", text: where, tabId: tab.id } });
  }
  const next = W.updateTabById(ws, tab.id, (t) => ({ ...t, focus: panel.id, tree: goto ? replacePanel(t.tree, panel.id, { ...panel, state: { ...panel.state, goto } }) : t.tree }));
  return done(tab.id, `${where} was already open in another tab`, { ws: next, notice: { kind: "file", text: where, tabId: tab.id } });
}

/** One function per command of `assets/control/commands.json`. */
export const HANDLERS = { status, open };

/**
 * Handles one request. `context`: `ws`, `request` (`{ command, args, session, space, cwd, version }`),
 * `shown` (caller → the tab it got), `isUnsaved(panel)`, `viewerFor(path)`, `previewFor(path)`.
 * Returns `reply` and, when something changes, `ws`, `shown`, `replaced` (a panel that is gone),
 * `reveal` (a position in a visible editor) and `notice` (`{ kind, text, tabId }`).
 */
export function handleControl(context) {
  const name = context.request?.command;
  if (!Object.hasOwn(HANDLERS, name)) return fail(`unknown command ${name}`);
  const caller = resolveCaller(context.ws, context.request);
  return caller.error ? fail(caller.error) : HANDLERS[name](context, caller);
}
