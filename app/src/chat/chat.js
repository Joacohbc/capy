// The bus of the agents (D71) as a chat: which conversations there are and what is new in each one.

import { t } from "@/lib/i18n.js";

const GROUP_GAP_S = 300;

const directKey = (members) => `direct:${Object.keys(members).sort().join(",")}`;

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
  const connected = new Map(chat.connected.map((peer) => [peer.terminal, peer]));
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
      const [terminal, started] = id.split(":").map(Number);
      const isOpen = open.get(terminal) === started;
      const entry = isOpen ? agents.find((one) => one.sessionId === terminal) : null;
      const peer = isOpen ? connected.get(terminal) : null;
      // Without a panel, the Space of the entry is only where it would open.
      const spaceId = (entry?.detached ? null : entry?.spaceId) ?? peer?.space?.id ?? Object.keys(orchestrators).find((id) => isOpen && orchestrators[id] === `${terminal}:${started}`) ?? "";
      return { terminal, started, isOpen, name: nameOf(peer?.name ?? name), agent: peer?.agent ?? entry?.agent ?? null, space: (entry?.detached ? peer?.space?.name : null) ?? entry?.space ?? peer?.space?.name ?? "", spaceId };
    });
    const title = all.map((one) => one.name).join(" · ");
    const room = all.every((one) => one.isOpen) ? { direct: all.map((one) => [one.terminal, one.started]) } : null;
    const lead = all.length === 1 && all[0].isOpen && all[0].spaceId && orchestrators[all[0].spaceId] === `${all[0].terminal}:${all[0].started}` ? all[0].spaceId : null;
    const listens = all.some((one) => one.isOpen && (listening[`${one.terminal}:${one.started}`] ?? 0) > now);
    return add(directKey(members), { kind: "direct", title, members: all, room, leads: lead, listens });
  };

  add("global", { kind: "global", title: t("Todos"), room: "global" });
  if (currentSpace) addSpace(currentSpace);
  for (const peer of chat.connected) peer.topics.forEach(addTopic);
  for (const { agent, sessionId } of agents) if (open.has(sessionId)) addDirect({ [`${sessionId}:${open.get(sessionId)}`]: agent });
  for (const peer of chat.connected) addDirect({ [`${peer.terminal}:${peer.started}`]: peer.name });
  for (const message of chat.messages) {
    const { channel, target, space } = message;
    const conversation =
      channel === "direct" ? addDirect(message.members) : channel === "topic" ? addTopic(target) : channel === "space" ? addSpace(target, space?.id === target ? space.name : null) : found.get("global");
    // One that closed is only known by what it wrote.
    if (conversation.members?.length === 1 && !message.isUser) conversation.members[0].agent ??= message.agent;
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

/** What agents wrote only to the user, who has not seen it: how many, and the first one. */
export function unreadForUser(rooms) {
  const own = rooms.filter((room) => room.kind === "direct" && room.members.length === 1);
  const first = own.find((room) => room.unread)?.last ?? null;
  return { count: own.reduce((sum, room) => sum + room.unread, 0), first };
}

/** Whether a message goes under the name of the one before it. */
export const isFollowUp = (message, before) => Boolean(before) && before.from === message.from && before.agent === message.agent && message.at - before.at < GROUP_GAP_S;
