import { describe, expect, it } from "vitest";
import { conversationOf, conversations, isFollowUp, orchestratorRoom, unreadForUser } from "@/chat/chat.js";

let number = 0;
const message = (from, extra) => ({ number: ++number, at: 100, from, agent: from === "user" ? null : from, isUser: from === "user", channel: "global", target: null, members: {}, space: null, text: "hi", files: [], heard: [], ...extra });
const world = { spaces: [{ id: "s1", name: "Shop" }], agents: [{ agent: "codex", sessionId: 2, spaceId: "s1", space: "Shop" }], currentSpace: "s1" };
const chat = (messages = [], extra = {}) => ({ messages, open: [[1, 5], [2, 5]], connected: [{ name: "backend", agent: "claude", terminal: 1, started: 5, space: { id: "s2", name: "Api" }, topics: ["api"] }], seen: {}, ...extra });
const find = (rooms, title) => rooms.find((room) => room.title === title);

describe("the chat of the agents", () => {
  it("offers everyone, the Space, the topics and each open agent before there is any message", () => {
    const rooms = conversations(chat(), world);
    expect(rooms.map(({ kind, title, room }) => [kind, title, room])).toEqual([
      ["global", "Todos", "global"],
      ["space", "Shop", { space: "s1" }],
      ["topic", "#api", { topic: "api" }],
      ["direct", "backend", { direct: [[1, 5]] }],
      ["direct", "codex", { direct: [[2, 5]] }],
    ]);
  });

  it("puts what the user answers in the same conversation", () => {
    const both = { "1:5": "claude", "2:5": "codex" };
    const rooms = conversations(chat([message("claude", { channel: "direct", members: both }), message("user", { channel: "direct", members: both }), message("claude", { channel: "direct", members: { "1:5": "claude" } })]), world);
    expect(find(rooms, "backend · codex").messages).toHaveLength(2);
    expect(find(rooms, "backend").messages).toHaveLength(1);
  });

  it("keeps the conversation of an agent that closed, without a way to write", () => {
    const old = message("claude", { channel: "direct", members: { "1:4": "old" } });
    const rooms = conversations(chat([old]), world);
    expect(find(rooms, "old")).toMatchObject({ room: null, messages: [old], members: [{ agent: "claude" }] });
    expect(find(rooms, "backend").messages).toEqual([]);
  });

  it("counts what the user has not seen, and apart what is only for the user", () => {
    const direct = message("claude", { channel: "direct", members: { "1:5": "claude" } });
    const messages = [message("claude"), message("user"), message("claude"), direct];
    const rooms = conversations(chat(messages, { seen: { global: messages[0].number } }), world);
    expect(find(rooms, "Todos").unread).toBe(1);
    expect(unreadForUser(rooms)).toEqual({ count: 1, first: direct.number });
    expect(conversationOf(rooms, direct.number)).toBe("direct:1:5");
    expect(conversationOf(rooms, null)).toBeNull();
  });

  it("names a Space that this window does not have", () => {
    const rooms = conversations(chat([message("claude", { channel: "space", target: "s9", space: { id: "s9", name: "Far" } })]), world);
    expect(find(rooms, "Far").messages).toHaveLength(1);
  });

  it("groups what one agent says in a row", () => {
    const first = message("claude");
    expect(isFollowUp(message("claude", { at: 200 }), first)).toBe(true);
    expect(isFollowUp(message("claude", { at: 900 }), first)).toBe(false);
    expect(isFollowUp(message("codex"), first)).toBe(false);
    expect(isFollowUp(first, undefined)).toBe(false);
  });
});

describe("the orchestrator in the chat", () => {
  const world = {
    spaces: [{ id: "s1", name: "Shop" }, { id: "s2", name: "Api" }],
    agents: [
      { agent: "claude", sessionId: 1, spaceId: "s1", space: "Shop" },
      { agent: "codex", sessionId: 2, spaceId: "s1", space: "Shop" },
      { agent: "agy", sessionId: 3, spaceId: "s2", space: "Api" },
    ],
    currentSpace: "s1",
  };
  const roomChat = (extra = {}) => ({
    messages: [],
    open: [[1, 5], [2, 5], [3, 5]],
    connected: [],
    orchestrators: { s1: "2:5", s2: "3:5" },
    listening: { "2:5": 9_999_999_999 },
    seen: {},
    ...extra,
  });

  it("puts the one that leads the current Space first, with leads, listens and spaceId", () => {
    const fromCodex = message("codex", { channel: "direct", members: { "2:5": "codex" } });
    const rooms = conversations(roomChat({ messages: [fromCodex] }), world);
    expect(rooms[0].key).toBe("direct:2:5");
    expect(rooms[0]).toMatchObject({ leads: "s1", listens: true, members: [{ spaceId: "s1" }], messages: [fromCodex] });
    expect(find(rooms, "claude")).toMatchObject({ leads: null, listens: false, members: [{ spaceId: "s1" }] });
    expect(find(rooms, "agy")).toMatchObject({ leads: "s2", listens: false, members: [{ spaceId: "s2" }] });
    expect(rooms.filter((room) => room.key === "direct:2:5")).toHaveLength(1);
    expect(new Set(rooms.map((room) => room.key)).size).toBe(rooms.length);
    expect(find(rooms, "Todos")).toBeDefined();
  });

  it("does not take for the Space of an agent without a panel the one where it would open", () => {
    const [claude, codex, agy] = world.agents;
    const agents = [claude, { ...codex, detached: true, space: "no panel" }, { ...agy, detached: true, spaceId: "s1", space: "no panel" }];
    const connected = [{ name: "tests", agent: "codex", terminal: 2, started: 5, space: { id: "s2", name: "Api" }, topics: [] }];
    const rooms = conversations(roomChat({ orchestrators: { s2: "3:5" }, connected }), { ...world, agents });
    expect(find(rooms, "tests").members[0]).toMatchObject({ spaceId: "s2", space: "Api" });
    expect(find(rooms, "agy"), "it can still be removed").toMatchObject({ leads: "s2", members: [{ spaceId: "s2" }] });
    const unknown = conversations(roomChat({ orchestrators: {} }), { ...world, agents });
    expect(find(unknown, "agy").members[0].spaceId).toBe("");
  });

  it("finds the orchestrator room of the current Space or none", () => {
    const rooms = conversations(roomChat(), world);
    expect(orchestratorRoom(rooms, "s1")).toBe("direct:2:5");
    expect(orchestratorRoom(rooms, "s2")).toBe("direct:3:5");
    expect(orchestratorRoom(rooms, "s9")).toBeNull();
    expect(orchestratorRoom(conversations(roomChat({ orchestrators: {} }), world), "s1")).toBeNull();
    expect(orchestratorRoom(conversations(roomChat({ open: [[1, 5], [3, 5]] }), world), "s1")).toBeNull();
  });
});
