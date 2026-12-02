// `capy pet …` on the UI side (.docs/domain-model.md §6): a request from `ui.sock`
// (`capy_core::petctl`) → which pet it is for, the reply printed in the terminal and the effect on
// the pets. Pure. Replies are read in a terminal by people and agents, like the CLI's own text, so
// they are in English and do not go through t().

import { linkPet } from "@/pets/instances.js";

export const MAX_SAY = 140;
export const EMOTES = ["happy", "jump", "sit", "sleep", "wake"];

const clean = (text) => String(text ?? "").replace(/[\p{Cc}]/gu, " ").split(/\s+/).filter(Boolean).join(" ").slice(0, MAX_SAY);
/** Whether a pet follows the terminal a request runs in: by panel first (it survives a new session id), else by session. */
const linkedTo = (p, session, panelId = null) =>
  session != null && p.link != null && p.link.host == null && (panelId && p.link.panelId ? p.link.panelId === panelId : p.link.sessionId === session);

/** The pet a request is for: `--pet` (id or name), else the one linked to its terminal, else the only one. */
export function findPet(pets, kindName, { pet = null, session = null, panelId = null }) {
  if (pet) {
    const q = pet.toLowerCase();
    const byId = pets.find((p) => p.id === pet);
    if (byId) return { pet: byId };
    const named = pets.filter((p) => (p.name ?? kindName(p.kind)).toLowerCase() === q);
    if (named.length === 1) return { pet: named[0] };
    return { error: named.length ? `several pets are called «${pet}»; use its id (capy pet list)` : `no pet is called «${pet}»` };
  }
  const linked = pets.find((p) => linkedTo(p, session, panelId));
  if (linked) return { pet: linked };
  if (pets.length === 1) return { pet: pets[0] };
  return { error: pets.length ? "there are several pets: pass --pet <name>, or link one to this terminal (capy pet link --pet <name>)" : "there are no pets (palette: «Pets: add…»)" };
}

/**
 * Handles one request → `{ reply, pets?, effect? }`: `pets` is the new list when it changed (a link),
 * `effect` what to show on a pet (`{ id, say }` or `{ id, emote }`).
 */
export function handlePetRequest(pets, kindName, request) {
  const { action, session = null, panelId = null } = request ?? {};
  const fail = (message) => ({ reply: { ok: false, message, pets: [] } });
  if (action === "list") {
    const list = pets.map((p) => ({ id: p.id, name: p.name ?? kindName(p.kind), kind: p.kind, linked: linkedTo(p, session, panelId) }));
    return { reply: { ok: true, message: list.length ? "" : "there are no pets", pets: list } };
  }
  const found = findPet(pets, kindName, request);
  if (found.error) return fail(found.error);
  const { pet } = found;
  const name = pet.name ?? kindName(pet.kind);
  const ok = (message, extra = {}) => ({ reply: { ok: true, message, pets: [] }, ...extra });
  if (action === "say") {
    const text = clean(request.text);
    return text ? ok("", { effect: { id: pet.id, say: text } }) : fail("say needs a text");
  }
  if (action === "emote") {
    return EMOTES.includes(request.emote) ? ok("", { effect: { id: pet.id, emote: request.emote } }) : fail(`emote needs one of: ${EMOTES.join(", ")}`);
  }
  if (action === "link" || action === "unlink") {
    if (session == null) return fail(`${action} only works inside a capy terminal`);
    if (action === "unlink") {
      if (!linkedTo(pet, session, panelId)) return fail(`«${name}» is not linked to this terminal`);
      return ok(`«${name}» is no longer linked to this terminal`, { pets: linkPet(pets, pet.id, null) });
    }
    return ok(`«${name}» now follows the agent in this terminal`, { pets: linkPet(pets, pet.id, { host: null, sessionId: session, panelId }) });
  }
  return fail("unknown command");
}
