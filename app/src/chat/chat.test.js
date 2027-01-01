import { describe, expect, it } from "vitest";
import { answersElsewhere, conversationOf, conversations, isFollowUp, orchestratorRoom, unreadForUser } from "@/chat/chat.js";

let number = 0;
const message = (from, extra) => ({ number: ++number, at: 100, from, agent: from === "user" ? null : from, isUser: from === "user", channel: "global", target: null, members: {}, space: null, text: "hi", files: [], heard: [], ...extra });
const world = { spaces: [{ id: "s1", name: "Shop" }], agents: [{ agent: "codex", sessionId: 2, spaceId: "s1", space: "Shop" }], currentSpace: "s1" };
const chat = (messages = [], extra = {}) => ({ messages, open: [[1, 5], [2, 5]], connected: [{ name: "backend", agent: "claude", terminal: 1, started: 5, space: { id: "s2", name: "Api" }, topics: ["api"] }], seen: {}, ...extra });
const find = (rooms, title) => rooms.find((room) => room.title === title);
const boss = { name: "boss", agent: "claude", terminal: 1, started: 5, space: { id: "s2", name: "Api" }, topics: [], guest: false };
const guest = (name) => ({ name, agent: null, terminal: 1, started: 5, space: { id: "s2", name: "Api" }, topics: [], guest: true });
const guests = (...names) => ({
  open: [[1, 5]],
  connected: [boss, ...names.map(guest)],
  guests: names.map((name) => `1:5:${name}`),
});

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

  it("finds the answers that went to a direct conversation, until they are seen", () => {
    const to = { channel: "direct", members: { "1:5": "claude" } };
    const topic = { channel: "topic", target: "api" };
    const messages = [message("claude", to), message("user", topic), message("claude", to), message("user", topic)];
    const keys = (title, seen) => {
      const rooms = conversations(chat(messages, { seen }), world);
      return answersElsewhere(rooms, find(rooms, title)).map((room) => room.key);
    };
    expect(keys("#api", {}), "also after the user wrote again").toEqual(["direct:1:5"]);
    expect(keys("#api", { "direct:1:5": messages[2].number })).toEqual([]);
    expect(keys("Todos", {}), "the user wrote nothing there").toEqual([]);
    expect(keys("codex", {})).toEqual([]);
    messages.splice(2, 1);
    expect(keys("#api", {}), "it was from before the user asked").toEqual([]);
    const rooms = conversations(chat(messages), world);
    expect(answersElsewhere(rooms, null)).toEqual([]);
  });

  it("tells only of who could read what the user wrote, and never from or to another kind of conversation", () => {
    const only = (key, name) => ({ channel: "direct", members: { [key]: name } });
    const both = { channel: "direct", members: { "1:5": "claude", "2:5": "codex" } };
    const place = (id) => ({ space: { id, name: id } });
    const keys = (messages, key) => {
      const rooms = conversations(chat(messages, { open: [[1, 5], [2, 5], [3, 5]] }), world);
      return answersElsewhere(rooms, rooms.find((room) => room.key === key)).map((room) => room.key);
    };
    const space = { channel: "space", target: "s1" };
    const far = message("claude", { ...only("1:5", "claude"), ...place("s2") });
    const near = message("codex", { ...only("2:5", "codex"), ...place("s1") });
    const third = message("agy", { ...only("3:5", "agy"), ...place("s1") });
    const asked = (extra) => message("user", { ...extra, number: 0.5 });
    expect(keys([asked(space), far, near], "space:s1")).toEqual(["direct:2:5"]);
    expect(keys([asked(both), near, third], "direct:1:5,2:5")).toEqual(["direct:2:5"]);
    expect(keys([asked(only("2:5", "codex")), far], "direct:2:5"), "it is read where it was asked").toEqual([]);
    expect(keys([asked({}), message("claude", both)], "global"), "the others see that one").toEqual([]);
    expect(keys([asked({}), message("user", only("1:5", "claude"))], "global"), "the user wrote it").toEqual([]);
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

  it("shows each guest of a terminal as its own conversation", () => {
    const rooms = conversations(chat([], guests("tester", "writer")), world);
    const direct = rooms.filter((room) => room.kind === "direct");
    expect(direct.map(({ key, title }) => [key, title])).toEqual([
      ["direct:1:5", "boss"],
      ["direct:1:5:tester", "tester"],
      ["direct:1:5:writer", "writer"],
    ]);
  });

  it("writes to a guest in its own room, not the one of its terminal", () => {
    const rooms = conversations(chat([], guests("tester")), world);
    expect(find(rooms, "tester").room).toEqual({ direct: [[1, 5, "tester"]] });
    expect(find(rooms, "boss").room).toEqual({ direct: [[1, 5]] });
  });

  it("keeps a guest that left, without a way to write to it", () => {
    const old = message("tester", { agent: null, channel: "direct", members: { "1:5:tester": "tester" } });
    const rooms = conversations(chat([old], { open: [[1, 5]], connected: [boss], guests: [] }), world);
    expect(find(rooms, "tester")).toMatchObject({ room: null, messages: [old] });
  });

  it("keeps a direct conversation between an agent and its guest apart from the one with the user", () => {
    const msg = message("boss", { channel: "direct", members: { "1:5": "boss", "1:5:tester": "tester" } });
    const rooms = conversations(chat([msg], guests("tester")), world);
    const between = rooms.find((room) => room.kind === "direct" && room.members.length === 2);
    expect(between).toMatchObject({
      key: "direct:1:5,1:5:tester",
      title: "boss · tester",
      room: { direct: [[1, 5], [1, 5, "tester"]] },
    });
    expect(between.messages).toEqual([msg]);
    expect(find(rooms, "boss").messages).toEqual([]);
  });

  it("counts what a guest writes to the user as unread", () => {
    const msg = message("tester", { agent: null, channel: "direct", members: { "1:5:tester": "tester" } });
    const rooms = conversations(chat([msg], guests("tester")), world);
    expect(unreadForUser(rooms)).toEqual({ count: 1, first: msg.number });
  });

  it("does not group what an agent and its guest say within a minute", () => {
    const first = message("boss", { at: 100, agent: "claude" });
    const second = message("tester", { at: 120, agent: null });
    expect(isFollowUp(second, first)).toBe(false);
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

  it("never takes a guest for the orchestrator that invited it", () => {
    const now = 1000;
    const boss = { name: "boss", agent: "claude", terminal: 1, started: 5, space: { id: "s1", name: "Shop" }, topics: [], guest: false };
    const rooms = conversations(
      { messages: [], open: [[1, 5]], connected: [boss, { ...boss, name: "tester", agent: null, guest: true }], guests: ["1:5:tester"], seen: {}, orchestrators: { s1: "1:5" }, listening: { "1:5:tester": now + 30 } },
      world,
      now,
    );
    expect(find(rooms, "boss")).toMatchObject({ leads: "s1", listens: false });
    expect(find(rooms, "tester")).toMatchObject({ leads: null, listens: true, members: [{ guest: "tester", spaceId: "s1" }] });
    expect(orchestratorRoom(rooms, "s1")).toBe("direct:1:5");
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
