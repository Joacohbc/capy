import { describe, expect, it } from "vitest";
import { conversationOf, conversations, isFollowUp, unreadForUser } from "@/chat/chat.js";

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
