// The user's pets, persisted as `$XDG_STATE_HOME/capy/pets.json`. A kind whose plugin is not
// loaded is kept (not drawn) so disabling a plugin for a while never loses its pets.

export const MAX_PETS = 20;
const MAX_NAME = 40;

const num = (value) => (typeof value === "number" && Number.isFinite(value) ? value : 0);
const cleanName = (name) => (typeof name === "string" && name.trim() ? name.trim().slice(0, MAX_NAME) : null);

export function addPet(list, { id, kind, name = null, x = 0, y = 0 }) {
  if (list.length >= MAX_PETS) return list;
  return [...list, { id, kind, name: cleanName(name), x: num(x), y: num(y) }];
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

export const serializePets = (list) => JSON.stringify(list.map(({ id, kind, name, x, y }) => ({ id, kind, name, x, y })));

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
    .map((p) => ({ id: p.id, kind: p.kind, name: cleanName(p.name), x: num(p.x), y: num(p.y) }));
}
