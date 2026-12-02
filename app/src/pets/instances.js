// The user's pets, persisted as `$XDG_STATE_HOME/capy/pets.json`. A kind whose plugin is not
// loaded is kept (not drawn) so disabling a plugin for a while never loses its pets. A pet may be
// linked to a terminal (`link: { host, sessionId, panelId }`) and react to the agent running in it.

export const MAX_PETS = 20;
const MAX_NAME = 40;

const num = (value) => (typeof value === "number" && Number.isFinite(value) ? value : 0);
/** A pet's name: no control characters (it is printed by `capy pet list`), trimmed and capped. */
const cleanName = (name) => {
  const text = typeof name === "string" ? name.replace(/[\p{Cc}\p{Cf}]/gu, " ").trim() : "";
  return text ? text.slice(0, MAX_NAME) : null;
};

export function addPet(list, { id, kind, name = null, x = 0, y = 0 }) {
  if (list.length >= MAX_PETS) return list;
  return [...list, { id, kind, name: cleanName(name), x: num(x), y: num(y), link: null }];
}

/** The name a new pet gets from what was typed: trimmed and capped, or null (it shows its kind's name). */
export const typedName = (text) => cleanName(text);

export const removePet = (list, id) => list.filter((p) => p.id !== id);

/** Picker labels: the pet's name, else its kind's; repeated labels get a number («Capybara 2»). */
export function removeLabels(list, kindName) {
  const base = list.map((p) => p.name ?? kindName(p.kind));
  const seen = new Map();
  return base.map((label) => {
    if (base.filter((b) => b === label).length < 2) return label;
    const n = (seen.get(label) ?? 0) + 1;
    seen.set(label, n);
    return `${label} ${n}`;
  });
}
export const renamePet = (list, id, name) => list.map((p) => (p.id === id ? { ...p, name: cleanName(name) } : p));
export const movePet = (list, id, x, y) => list.map((p) => (p.id === id ? { ...p, x: num(x), y: num(y) } : p));

/**
 * A terminal a pet follows: `{ host (null: this machine), sessionId, panelId }`, or null. The panel
 * id survives what changes the session id (a recovered terminal after a reboot, a new shell).
 */
function cleanLink(link) {
  if (!link || !Number.isSafeInteger(link.sessionId) || link.sessionId < 0) return null;
  const panelId = typeof link.panelId === "string" && link.panelId ? link.panelId : null;
  return { host: typeof link.host === "string" && link.host ? link.host : null, sessionId: link.sessionId, panelId };
}

const sameTerminal = (a, b) => Boolean(a && b && a.host === b.host && ((a.panelId && a.panelId === b.panelId) || a.sessionId === b.sessionId));

/** The agent entry (`{ panelId, host, sessionId, … }`) a link points to: by panel first, else by session. */
export function linkedEntry(link, entries) {
  if (!link) return null;
  return entries.find((e) => link.panelId && e.panelId === link.panelId && (e.host ?? null) === link.host)
    ?? entries.find((e) => e.sessionId === link.sessionId && (e.host ?? null) === link.host) ?? null;
}

/** Links a pet to a terminal (null unlinks it); a terminal has one pet at most, so others linked to it let go. */
export function linkPet(list, id, link) {
  const next = cleanLink(link);
  const same = (l) => sameTerminal(next, l);
  return list.map((p) => (p.id === id ? { ...p, link: next } : same(p.link) ? { ...p, link: null } : p));
}

export const serializePets = (list) => JSON.stringify(list.map(({ id, kind, name, x, y, link = null }) => ({ id, kind, name, x, y, link })));

export function parsePets(text) {
  let raw;
  try {
    raw = JSON.parse(text);
  } catch {
    return [];
  }
  if (!Array.isArray(raw)) return [];
  return raw
    .filter((p) => p && typeof p.id === "string" && p.id && typeof p.kind === "string" && p.kind)
    .slice(0, MAX_PETS)
    .map((p) => ({ id: p.id, kind: p.kind, name: cleanName(p.name), x: num(p.x), y: num(p.y), link: cleanLink(p.link) }));
}
