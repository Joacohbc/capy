// The bus of the agents (D71) as a chat: which conversations there are and what is new in each one.

import { t, tn } from "@/lib/i18n.js";

const GROUP_GAP_S = 300;

const directKey = (members) => `direct:${Object.keys(members).sort().join(",")}`;

const keyParts = (key) => {
  const [terminal, started, ...guest] = key.split(":");
  return { terminal: Number(terminal), started: Number(started), guest: guest.length ? guest.join(":") : null };
};

const peerKey = (peer) => `${peer.terminal}:${peer.started}${peer.guest ? `:${peer.name}` : ""}`;

function keyOf(message) {
  if (message.channel === "direct") return directKey(message.members);
  return message.channel === "global" ? "global" : `${message.channel}:${message.target}`;
}

/** What the core calls a terminal without an agent, and the user. */
export const nameOf = (name) => ({ someone: t("Una terminal"), user: t("Tú") })[name] ?? name;

/** The Spaces a conversation is of; none for a global one, or when nobody knows it any more. */
const spacesOf = (room) => (room.kind === "direct" ? room.members.map((one) => one.spaceId) : [room.spaceId]).filter(Boolean);
const isGlobal = (room) => room.kind === "global" || (room.kind === "topic" && !room.spaceId);
/** Agents that closed, and topics that ended. */
const isPast = (room) => (room.kind === "direct" ? !room.room : Boolean(room.isOver));

/**
 * Every conversation with something in it, and the ones the user can start: everyone, the active
 * Space, the topics that someone hears and each open agent. `room` is where `chat_say` writes;
 * without it nobody is there any more.
 */
export function conversations(chat, { spaces, agents, currentSpace }, now = Date.now() / 1000) {
  const found = new Map();
  const open = new Map(chat.open.map(([terminal, started]) => [terminal, started]));
  const connected = new Map(chat.connected.map((peer) => [peerKey(peer), peer]));
  const guestKeys = new Set(chat.guests ?? []);
  const orchestrators = chat.orchestrators ?? {};
  const listening = chat.listening ?? {};
  const add = (key, about) => {
    if (!found.has(key)) found.set(key, { key, messages: [], ...about });
    return found.get(key);
  };
  const nameOfSpace = (id, name) => spaces.find((s) => s.id === id)?.name ?? name ?? t("Otro espacio");
  const addSpace = (id, name) => add(`space:${id}`, { kind: "space", title: nameOfSpace(id, name), room: { space: id }, spaceId: id });
  const addTopic = (key, place) => {
    const { name: topic = key, space = null, followers = [], isOver = false, endedBy = null } = chat.topics?.[key] ?? {};
    return add(`topic:${key}`, { kind: "topic", title: `#${topic}`, room: { topic: key }, spaceId: space, spaceName: space && nameOfSpace(space, place?.id === space ? place.name : null), followers, isOver, endedBy });
  };
  const addDirect = (members) => {
    const all = Object.entries(members).map(([id, name]) => {
      const { terminal, started, guest } = keyParts(id);
      const isOpen = open.get(terminal) === started && (!guest || guestKeys.has(id));
      const entry = isOpen && !guest ? agents.find((one) => one.sessionId === terminal) : null;
      const peer = isOpen ? connected.get(id) : null;
      // Without a panel, the Space of the entry is only where it would open.
      const own = entry?.detached ? null : entry;
      return {
        key: id,
        terminal,
        started,
        guest,
        isOpen,
        name: nameOf(peer?.name ?? name),
        isNamed: !isOpen || Boolean(peer || guest),
        tab: own?.label ?? "",
        state: entry?.state ?? null,
        agent: guest ? null : (peer?.agent ?? entry?.agent ?? null),
        space: own?.space ?? peer?.space?.name ?? entry?.space ?? "",
        spaceId: own?.spaceId ?? peer?.space?.id ?? (isOpen ? Object.keys(orchestrators).find((space) => orchestrators[space] === id) : null) ?? "",
      };
    });
    const title = all.map((one) => one.name).join(" · ");
    const room = all.every((one) => one.isOpen) ? { direct: all.map((one) => (one.guest ? [one.terminal, one.started, one.guest] : [one.terminal, one.started])) } : null;
    const [only] = all;
    const leads = all.length === 1 && only.isOpen && only.spaceId && orchestrators[only.spaceId] === only.key ? only.spaceId : null;
    const listens = all.some((one) => one.isOpen && (listening[one.key] ?? 0) > now);
    return add(directKey(members), { kind: "direct", title, members: all, room, leads, listens });
  };

  add("global", { kind: "global", title: t("Todos"), room: "global" });
  if (currentSpace) addSpace(currentSpace);
  for (const { spaceId, sessionId, detached } of agents) if (!detached && open.has(sessionId)) addSpace(spaceId);
  for (const peer of chat.connected) peer.topics.forEach((key) => addTopic(key, peer.space));
  for (const { agent, sessionId } of agents) if (open.has(sessionId)) addDirect({ [`${sessionId}:${open.get(sessionId)}`]: agent });
  for (const peer of chat.connected) if (!peer.guest || guestKeys.has(peerKey(peer))) addDirect({ [peerKey(peer)]: peer.name });
  const known = new Set(chat.known ?? []);
  // The bus only knows who used it: one that never did waits for what is said to its Space.
  const silent = agents.filter((one) => !one.detached && open.has(one.sessionId) && !known.has(`${one.sessionId}:${open.get(one.sessionId)}`));
  const silentFor = ({ channel, target, at }) => (channel === "space" ? silent.filter((one) => one.spaceId === target && at >= open.get(one.sessionId)).map((one) => one.agent) : []);
  const answers = new Map();
  const asked = new Map(chat.messages.map((one) => [one.number, one]));
  // What the user asked is not answered by what one agent tells another of it.
  const isAnswer = ({ replyTo, channel, members }) => replyTo != null && !(asked.get(replyTo)?.isUser && channel === "direct" && Object.keys(members).length > 1);
  for (const one of chat.messages.filter(isAnswer)) {
    const { replyTo, from } = one;
    answers.set(replyTo, [...new Set([...(answers.get(replyTo) ?? []), from])]);
  }
  for (const said of chat.messages) {
    const message = { ...said, waiting: [...(said.waiting ?? []), ...silentFor(said)], answeredBy: answers.get(said.number) ?? [] };
    const { channel, target, space } = message;
    const conversation =
      channel === "direct" ? addDirect(message.members) : channel === "topic" ? addTopic(target, space) : channel === "space" ? addSpace(target, space?.id === target ? space.name : null) : found.get("global");
    // One that closed is only known by what it wrote.
    if (conversation.members?.length === 1 && !message.isUser && !conversation.members[0].guest) conversation.members[0].agent ??= message.agent;
    const author = !message.isUser && conversation.members?.find((one) => !one.isOpen && !one.spaceId && message.members[one.key] === message.from);
    if (author && space) Object.assign(author, { spaceId: space.id, space: space.name });
    conversation.messages.push(message);
  }
  const order = ["global", "space", "topic", "direct"];
  const lastOf = (one) => one.messages.at(-1)?.number ?? 0;
  return [...found.values()]
    .map((one) => ({ ...one, last: lastOf(one), unread: one.messages.filter((m) => !m.isUser && m.number > (chat.seen[one.key] ?? 0)).length }))
    .sort((a, b) => Number(b.leads === currentSpace && currentSpace != null) - Number(a.leads === currentSpace && currentSpace != null) || order.indexOf(a.kind) - order.indexOf(b.kind) || b.last - a.last || a.title.localeCompare(b.title));
}

/** Whether it is in the list of a Space: what is of it, what all of them share, and what nobody knows where it was. */
export const isInSpace = (room, spaceId) => isGlobal(room) || !spacesOf(room).length || spacesOf(room).includes(spaceId);

/**
 * The list of the chat: the conversations of one Space, or those of every Space when `spaceId` is
 * null, one group for each and the current one first. What ended goes apart, in the group `past`.
 */
export function listing(rooms, { spaceId = null, currentSpace = null, spaces = [] } = {}) {
  const [now, past] = [[], []];
  for (const room of rooms) if (!spaceId || isInSpace(room, spaceId)) (isPast(room) ? past : now).push(room);
  const kinds = (...names) => now.filter((room) => names.includes(room.kind));
  const last = { key: "past", title: t("Anteriores"), rooms: past };
  if (spaceId) {
    const lead = now.filter((room) => room.leads === spaceId);
    const rest = (...names) => kinds(...names).filter((room) => !lead.includes(room));
    return [
      { key: "lead", title: t("Orquestador"), icon: "crown", rooms: lead },
      { key: "general", title: t("General"), rooms: rest("space", "global") },
      { key: "topics", title: t("Temas"), rooms: rest("topic") },
      { key: "direct", title: t("Directos"), rooms: rest("direct") },
      last,
    ].filter((group) => group.rooms.length);
  }
  const groups = new Map();
  const groupOf = (id, name) => {
    if (!groups.has(id)) groups.set(id, { key: `space:${id}`, title: name, rooms: [] });
    return groups.get(id);
  };
  const order = [...spaces].sort((a, b) => Number(b.id === currentSpace) - Number(a.id === currentSpace));
  for (const { id, name } of order) groupOf(id, name);
  const [shared, lost] = [[], []];
  for (const room of now) {
    const [id] = spacesOf(room);
    if (isGlobal(room)) shared.push(room);
    else if (!id) lost.push(room);
    else groupOf(id, room.spaceName ?? room.members?.find((one) => one.spaceId === id)?.space ?? room.title).rooms.push(room);
  }
  const rank = (room) => (room.leads ? 0 : ["space", "topic", "direct"].indexOf(room.kind) + 1);
  for (const group of groups.values()) group.rooms.sort((a, b) => rank(a) - rank(b));
  return [...groups.values(), { key: "global", title: t("Global"), rooms: shared }, { key: "lost", title: t("Sin espacio"), rooms: lost }, last].filter((group) => group.rooms.length);
}

/** The agents that the user can choose to lead a Space. */
export const candidates = (rooms, spaceId) => rooms.filter((room) => room.kind === "direct" && room.members.length === 1).map((room) => room.members[0]).filter((one) => one.isOpen && !one.guest && one.spaceId === spaceId);

/** Whether the user can clear it: there is something in it, or it is a topic. */
export const canClear = (room) => room.kind === "topic" || (room.kind === "direct" && room.messages.length > 0);

/** What is lost when the user clears those conversations, and what `chat_clear` is asked: only up to what they see now. */
export function clearing(rooms) {
  const messages = rooms.flatMap((room) => room.messages);
  return {
    rooms: rooms.map((room) => ({
      room: room.kind === "topic" ? room.room : { direct: room.members.map((one) => (one.guest ? [one.terminal, one.started, one.guest] : [one.terminal, one.started])) },
      until: room.last,
    })),
    messages: messages.length,
    undelivered: messages.filter((message) => message.waiting?.length).length,
    followers: [...new Set(rooms.flatMap((room) => room.followers ?? []))],
  };
}

/** The red confirmation before the user clears those conversations. */
export function clearQuestion(rooms) {
  const { rooms: cleared, messages, undelivered, followers } = clearing(rooms);
  const [only] = rooms;
  const topics = rooms.filter((room) => room.kind === "topic").length;
  const about = { name: only.title, space: only.spaceName ?? "" };
  const one = topics ? t(only.spaceId ? "¿Eliminar el tema {name} de {space}?" : "¿Eliminar el tema global {name}?", about) : t("¿Vaciar la conversación con {name}?", about);
  return {
    message: rooms.length === 1 ? one : t("¿Eliminar {n} conversaciones anteriores?", { n: rooms.length }),
    detail: [
      messages ? tn(messages, "Se borra 1 mensaje.", "Se borran {n} mensajes.") : t("No tiene mensajes."),
      undelivered ? tn(undelivered, "1 aún no llegó a su destinatario, que ya no lo recibirá.", "{n} aún no llegaron a sus destinatarios, que ya no los recibirán.") : "",
      followers.length ? t("Lo siguen {names}: dejarán de seguirlo.", { names: followers.join(", ") }) : "",
      t("La memoria y las demás conversaciones no cambian."),
    ].filter(Boolean).join(" "),
    action: rooms.length === 1 && !topics ? t("Vaciar") : t("Eliminar"),
    rooms: cleared,
  };
}

/** Why a topic ended, for the user. */
export const endOf = (room) => (!room.isOver ? "" : room.endedBy ? t("{name} lo dio por terminado", { name: room.endedBy }) : t("Ya nadie lo sigue"));

/** The room with the conversation of the orchestrator of a Space, if there is one. */
export const orchestratorRoom = (rooms, spaceId) => (spaceId == null ? null : (rooms.find((room) => room.leads === spaceId)?.key ?? null));

/** The conversation of a message, by its number. */
export const conversationOf = (rooms, number) => (number == null ? null : (rooms.find((room) => room.messages.some((m) => m.number === number))?.key ?? null));

const isOnlyForUser = (room) => room.kind === "direct" && room.members.length === 1;

/** What agents wrote only to the user, who has not seen it: how many, and the first one. */
export function unreadForUser(rooms) {
  const own = rooms.filter(isOnlyForUser);
  const first = own.find((room) => room.unread)?.last ?? null;
  return { count: own.reduce((sum, room) => sum + room.unread, 0), first };
}

/**
 * The conversations where an agent wrote only to the user after they wrote in `room`: its answer
 * may be there, and who waits for it in `room` would not see it. Only who could read that.
 */
export function answersElsewhere(rooms, room) {
  const asked = room && !isOnlyForUser(room) ? room.messages.find((message) => message.isUser)?.number : null;
  if (asked == null) return [];
  const couldRead = (one, message) => {
    if (room.kind === "direct") return room.members.some((member) => member.key === one.members[0].key);
    return !room.spaceId || room.spaceId === message.space?.id;
  };
  const unreadOf = (one) => (one.unread ? one.messages.filter((message) => !message.isUser).slice(-one.unread) : []);
  return rooms.filter((one) => isOnlyForUser(one) && unreadOf(one).some((message) => message.number > asked && couldRead(one, message)));
}

/**
 * What capy knows of a message: if it still waits, who got it, and who answered it. Never that it was
 * read: an agent gets it, and nobody can tell what it did with it.
 */
export function deliveryOf(message, room) {
  const { heard = [], waiting = [], answeredBy = [], isUser } = message;
  const names = (list) => list.map(nameOf).join(", ");
  const total = heard.length + waiting.length;
  // What agents tell the user, who has it in front.
  if (!isUser && !total && !answeredBy.length) return null;
  // In a direct one somebody may have closed: that one does not get it any more.
  const isThere = (name) => room.kind !== "direct" || room.members.some((one) => one.isOpen && message.members[one.key] === name);
  const [queued, lost] = [waiting.filter(isThere), waiting.filter((name) => !isThere(name))];
  const left = [queued.length ? t("En cola: {names}", { names: names(queued) }) : "", lost.length ? t("No se entregó: {names}", { names: names(lost) }) : ""].filter(Boolean).join(" · ");
  const withLeft = (text) => [text, left].filter(Boolean).join(" · ");
  if (answeredBy.length) return withLeft(t("Respondió {names}", { names: names(answeredBy) }));
  if (!total) return t("No había nadie para recibirlo");
  if (!heard.length) return total > 1 ? left : lost.length ? t("No se entregó") : t("En cola");
  return withLeft(waiting.length ? t("Entregado a {n} de {total}: {names}", { n: heard.length, total, names: names(heard) }) : t("Entregado a {names}", { names: names(heard) }));
}

/** Whether a message goes under the name of the one before it. */
export const isFollowUp = (message, before) => Boolean(before) && before.from === message.from && before.agent === message.agent && message.at - before.at < GROUP_GAP_S;
