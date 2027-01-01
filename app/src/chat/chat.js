// The bus of the agents (D71) as a chat: which conversations there are and what is new in each one.

import { t } from "@/lib/i18n.js";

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
  const addSpace = (id, name) => add(`space:${id}`, { kind: "space", title: spaces.find((s) => s.id === id)?.name ?? name ?? t("Otro espacio"), room: { space: id } });
  const addTopic = (topic) => add(`topic:${topic}`, { kind: "topic", title: `#${topic}`, room: { topic } });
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
  for (const peer of chat.connected) peer.topics.forEach(addTopic);
  for (const { agent, sessionId } of agents) if (open.has(sessionId)) addDirect({ [`${sessionId}:${open.get(sessionId)}`]: agent });
  for (const peer of chat.connected) if (!peer.guest || guestKeys.has(peerKey(peer))) addDirect({ [peerKey(peer)]: peer.name });
  for (const message of chat.messages) {
    const { channel, target, space } = message;
    const conversation =
      channel === "direct" ? addDirect(message.members) : channel === "topic" ? addTopic(target) : channel === "space" ? addSpace(target, space?.id === target ? space.name : null) : found.get("global");
    // One that closed is only known by what it wrote.
    if (conversation.members?.length === 1 && !message.isUser && !conversation.members[0].guest) conversation.members[0].agent ??= message.agent;
    conversation.messages.push(message);
  }
  const order = ["global", "space", "topic", "direct"];
  const lastOf = (one) => one.messages.at(-1)?.number ?? 0;
  return [...found.values()]
    .map((one) => ({ ...one, last: lastOf(one), unread: one.messages.filter((m) => !m.isUser && m.number > (chat.seen[one.key] ?? 0)).length }))
    .sort((a, b) => Number(b.leads === currentSpace && currentSpace != null) - Number(a.leads === currentSpace && currentSpace != null) || order.indexOf(a.kind) - order.indexOf(b.kind) || b.last - a.last || a.title.localeCompare(b.title));
}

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
    return room.kind !== "space" || room.key === `space:${message.space?.id}`;
  };
  const unreadOf = (one) => (one.unread ? one.messages.filter((message) => !message.isUser).slice(-one.unread) : []);
  return rooms.filter((one) => isOnlyForUser(one) && unreadOf(one).some((message) => message.number > asked && couldRead(one, message)));
}

/** Whether a message goes under the name of the one before it. */
export const isFollowUp = (message, before) => Boolean(before) && before.from === message.from && before.agent === message.agent && message.at - before.at < GROUP_GAP_S;
