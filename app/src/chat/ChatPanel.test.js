// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { fromStore, writable } from "svelte/store";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), draw: vi.fn() }));
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke, isWebMode: () => false, isTauriRuntime: () => true, listen: async () => () => {} }));
vi.mock("@/icons/icons.js", () => ({ loadIcons: async () => {}, iconUrl: () => "" }));
vi.mock("@/chat/diagrams.js", () => ({ drawDiagram: mocks.draw }));

import ChatPanel from "@/chat/ChatPanel.svelte";
import { onLink } from "@/lib/links.js";

const said = (number, extra = {}) => ({ number, at: 100, from: "claude", agent: "claude", isUser: false, channel: "direct", target: null, members: { "1:5": "claude" }, space: null, text: "hi", files: [], heard: [], ...extra });
const roomOf = (key, messages, extra = {}) => ({ key, kind: "direct", title: key, members: [{ name: key, agent: "claude", isOpen: true, space: "" }], room: { direct: [[1, 5]] }, messages, last: messages.at(-1)?.number ?? 0, unread: 0, ...extra });
let shown = null;

function show(rooms, props = {}) {
  const target = document.body.appendChild(document.createElement("div"));
  shown = mount(ChatPanel, { target, props: { rooms, selected: rooms[0].key, ...props } });
  flushSync();
  const write = (text) => {
    const area = target.querySelector("textarea");
    area.value = text;
    area.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
    return area;
  };
  return { target, write, press: (element, key, extra = {}) => element.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...extra })) };
}

beforeEach(() => {
  mocks.invoke.mockReset().mockResolvedValue(undefined);
  mocks.draw.mockReset().mockResolvedValue('<svg viewBox="0 0 10 10"></svg>');
});
afterEach(() => {
  if (shown) unmount(shown);
  shown = null;
  document.body.replaceChildren();
});

it("sends with Enter, once, and keeps the text when it fails", async () => {
  const { write, press, target } = show([roomOf("a", [])], { agents: [{ agent: "claude", sessionId: 1 }] });
  mocks.invoke.mockRejectedValueOnce("ese agente ya no está abierto");
  const area = write("Hello");
  press(area, "Enter", { shiftKey: true });
  press(area, "Enter", { isComposing: true });
  expect(mocks.invoke).not.toHaveBeenCalled();
  press(area, "Enter");
  press(area, "Enter");
  await vi.waitFor(() => expect(target.textContent).toContain("ya no está abierto"));
  expect(mocks.invoke.mock.calls).toEqual([["chat_say", { room: { direct: [[1, 5]] }, text: "Hello", files: [], names: [{ agent: "claude", terminal: 1 }] }]]);
  expect(area.value).toBe("Hello");
  press(area, "Enter");
  await vi.waitFor(() => expect(area.value).toBe(""));
});

it("tells in a topic that the answer went to the direct conversation, and takes the user there", () => {
  const onSelect = vi.fn();
  const topic = { ...roomOf("topic:api", [said(1, { from: "user", agent: null, isUser: true, channel: "topic" })]), kind: "topic", title: "#api", room: { topic: "api" } };
  const { target } = show([topic, roomOf("backend", [said(2)], { unread: 1 })], { onSelect });
  const told = target.querySelector("footer [role=status] button");
  expect(told.textContent).toContain("backend te escribió en su conversación directa");
  told.click();
  expect(onSelect).toHaveBeenCalledWith("backend");
});

it("attaches a path, not the file", async () => {
  const { target, press } = show([roomOf("b", [])]);
  target.querySelector('[aria-label="Adjuntar la ruta de un archivo"]').click();
  flushSync();
  const input = target.querySelector(".files input");
  input.value = "/p/plan.md";
  input.dispatchEvent(new Event("input", { bubbles: true }));
  press(input, "Enter");
  flushSync();
  target.querySelector(".send").click();
  await vi.waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("chat_say", expect.objectContaining({ text: "", files: ["/p/plan.md"] })));
});

it("reads an attached file only when it is clicked", async () => {
  mocks.invoke.mockResolvedValue({ text: "let a = 1;" });
  const { target } = show([roomOf("c", [said(1, { files: ["/p/a.js"] })])]);
  expect(mocks.invoke).not.toHaveBeenCalled();
  target.querySelector(".chip .name").click();
  await vi.waitFor(() => expect(target.querySelector("pre")?.textContent).toBe("let a = 1;"));
  expect(mocks.invoke).toHaveBeenCalledWith("file_read", { path: "/p/a.js", host: null });
});

it("draws the diagrams, loads no image and opens a linked path in capy", async () => {
  const onOpenPath = vi.fn();
  const text = "# app\n\n![x](https://e.com/a.png)\n\n[plan](/p/my%20plan.md)\n\n<script>1</script>\n\n```mermaid\ngraph TD; A-->B\n```";
  const { target } = show([roomOf("d", [said(1, { text })])], { onOpenPath });
  await vi.waitFor(() => expect(target.querySelector(".drawing")).not.toBeNull());
  expect(mocks.draw).toHaveBeenCalledWith("graph TD; A-->B");
  expect(target.querySelector(".text img, .text script, .text [id]")).toBeNull();
  [...target.querySelectorAll(".text a")].find((a) => a.textContent === "plan").click();
  expect(onOpenPath).toHaveBeenCalledWith("/p/my plan.md");
});

it("follows the web links of a message, with https except on this machine", () => {
  const follow = vi.fn(async () => true);
  onLink(follow);
  const { target } = show([roomOf("w", [said(1, { text: "[a](http://a.b/x) [b](http://localhost:3000/y)" })])]);
  for (const link of target.querySelectorAll(".text a")) link.click();
  expect(follow.mock.calls).toEqual([["https://a.b/x"], ["http://localhost:3000/y"]]);
  onLink(async () => false);
});

it("marks as seen only what is in front of the user", () => {
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  const rooms = [roomOf("e", [said(4)], { unread: 1 })];
  show(rooms);
  expect(mocks.invoke).not.toHaveBeenCalled();
  unmount(shown);
  show(rooms, { focused: true });
  expect(mocks.invoke).toHaveBeenCalledWith("chat_see", { conversation: "e", number: 4 });
});

it("does not let the user write to an agent that closed", () => {
  const { target } = show([roomOf("f", [said(1)], { room: null })]);
  expect(target.querySelector("textarea")).toBeNull();
});

it("shows a guest and its space in the header", () => {
  const members = [{ name: "tester", agent: null, guest: "tester", isOpen: true, space: "Shop" }];
  const { target } = show([roomOf("tester", [], { members, room: { direct: [[1, 5, "tester"]] } })]);
  expect(target.querySelector("header").textContent).toContain("invitado, Shop");
});

it("sends to the room of a guest", async () => {
  const { write, press } = show([roomOf("tester", [], { room: { direct: [[1, 5, "tester"]] } })]);
  const area = write("Hi");
  press(area, "Enter");
  await vi.waitFor(() =>
    expect(mocks.invoke.mock.calls).toEqual([
      ["chat_say", { room: { direct: [[1, 5, "tester"]] }, text: "Hi", files: [], names: [] }],
    ]),
  );
});

it("takes the keyboard to the conversation that is chosen, and keeps each draft", async () => {
  const onSelect = vi.fn();
  const { target, write } = show([roomOf("g", []), roomOf("h", [])], { selected: null, focused: true, onSelect });
  target.querySelectorAll(".room")[0].click();
  flushSync();
  expect(document.activeElement).toBe(target.querySelector("textarea"));
  expect(onSelect).toHaveBeenCalledWith("g");
  write("half a thought");
  unmount(shown);
  document.body.replaceChildren();
  expect(show([roomOf("h", [])]).target.querySelector("textarea").value).toBe("");
  unmount(shown);
  expect(show([roomOf("g", [])]).target.querySelector("textarea").value).toBe("half a thought");
});

it("scrolls to the target message once per tick and does not jump to the end", async () => {
  const messages = Array.from({ length: 8 }, (_, i) => said(i + 1, { text: i + 1 === 7 ? "siete" : `m${i + 1}`, at: 100 + i }));
  const rooms = [roomOf("target", messages)];
  const targetStore = writable({ number: 7, tick: 1 });
  const current = fromStore(targetStore);
  const heightDesc = Object.getOwnPropertyDescriptor(Element.prototype, "scrollHeight");
  const topDesc = Object.getOwnPropertyDescriptor(Element.prototype, "scrollTop");
  const originalScrollIntoView = Element.prototype.scrollIntoView;
  const scrolled = [];
  let endScrolls = 0;
  Object.defineProperty(Element.prototype, "scrollHeight", {
    configurable: true,
    get() { return this.classList?.contains("messages") ? 1000 : heightDesc.get.call(this); },
  });
  Object.defineProperty(Element.prototype, "scrollTop", {
    configurable: true,
    get() { return topDesc.get.call(this); },
    set(value) {
      if (this.classList?.contains("messages") && value === 1000) endScrolls++;
      topDesc.set.call(this, value);
    },
  });
  Element.prototype.scrollIntoView = function () { scrolled.push(this); };
  try {
    const target = document.body.appendChild(document.createElement("div"));
    shown = mount(ChatPanel, { target, props: { rooms, selected: "target", get target() { return current.current; } } });
    flushSync();
    const article7 = [...target.querySelectorAll("article")].find((a) => a.textContent.includes("siete"));
    expect(article7).not.toBeNull();
    const hits = () => scrolled.filter((element) => element === article7).length;

    await vi.waitFor(() => expect(article7.classList.contains("is-target")).toBe(true));
    expect(hits()).toBeGreaterThan(0);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(endScrolls).toBe(0);

    const before = hits();
    targetStore.set({ number: 7, tick: 2 });
    flushSync();
    await vi.waitFor(() => expect(hits()).toBe(before + 1));
    expect(endScrolls).toBe(0);
  } finally {
    Element.prototype.scrollIntoView = originalScrollIntoView;
    Object.defineProperty(Element.prototype, "scrollHeight", heightDesc);
    Object.defineProperty(Element.prototype, "scrollTop", topDesc);
  }
});

it("does not lose the message it went to when one that was being sent arrives", async () => {
  const state = writable({ selected: "a", target: null });
  const current = fromStore(state);
  const [rooms, target] = [[roomOf("a", []), roomOf("b", [said(7, { text: "siete" })])], document.body.appendChild(document.createElement("div"))];
  let arrive;
  mocks.invoke.mockImplementationOnce(() => new Promise((resolve) => (arrive = resolve)));
  const onChanged = vi.fn();
  shown = mount(ChatPanel, { target, props: { rooms, agents: [], onChanged, get selected() { return current.current.selected; }, get target() { return current.current.target; } } });
  flushSync();
  const area = target.querySelector("textarea");
  area.value = "Hello";
  area.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
  area.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
  state.set({ selected: "b", target: { number: 7, tick: 1 } });
  flushSync();
  await vi.waitFor(() => expect(target.querySelector(".is-target")).not.toBeNull());
  arrive();
  await vi.waitFor(() => expect(onChanged).toHaveBeenCalled());
  flushSync();
  expect(target.querySelector(".is-target")).not.toBeNull();
});

it("takes the focus when it gets the keyboard, not with each change of its tab", () => {
  const layout = writable({ focus: "chat" });
  const asks = writable(0);
  const [tab, asked] = [fromStore(layout), fromStore(asks)];
  const other = document.body.appendChild(document.createElement("input"));
  const rooms = [roomOf("k", [said(1)])];
  const target = document.body.appendChild(document.createElement("div"));
  shown = mount(ChatPanel, { target, props: { rooms, selected: "k", get focused() { return tab.current.focus === "chat"; }, get focusTick() { return asked.current; } } });
  flushSync();
  const area = target.querySelector("textarea");
  expect(document.activeElement).toBe(area);
  other.focus();
  layout.set({ focus: "chat", title: "renamed" });
  flushSync();
  expect(document.activeElement).toBe(other);
  asks.set(1);
  flushSync();
  expect(document.activeElement).toBe(area);
  other.remove();
});

const agentRoom = (name, { leads = null, listens = false, spaceId = "s1", terminal = 1, started = 5 } = {}) => ({
  key: `direct:${terminal}:${started}`,
  kind: "direct",
  title: name,
  members: [{ name, agent: "claude", isOpen: true, space: "", spaceId, terminal, started }],
  room: { direct: [[terminal, started]] },
  messages: [],
  last: 0,
  unread: 0,
  leads,
  listens,
});
const buttonWith = (root, text) => [...root.querySelectorAll("button")].find((button) => button.textContent.includes(text));

it("groups the orchestrator first and opens its conversation when none is selected", () => {
  const spaces = [{ id: "s1", name: "Shop" }];
  const lead = agentRoom("lead", { leads: "s1", listens: true, spaceId: "s1", terminal: 1, started: 5 });
  const other = agentRoom("other", { leads: null, listens: false, spaceId: "s1", terminal: 2, started: 5 });
  const { target } = show([other, lead], { selected: null, currentSpace: "s1", spaces });
  const titles = [...target.querySelectorAll("nav h3")].map((heading) => heading.textContent);
  expect(titles[0]).toBe("Orquestador");
  const listed = [...target.querySelectorAll("nav .room")];
  expect(listed[0].textContent).toContain("lead");
  expect(listed.filter((room) => room.textContent.includes("lead"))).toHaveLength(1);
  expect(target.querySelector("header b").textContent).toBe("lead");
});

it("stays in the conversation that it opened when the orchestrator changes", () => {
  const lead = agentRoom("lead", { leads: "s1", terminal: 1 });
  const other = agentRoom("other", { terminal: 2 });
  const state = writable([lead, other]);
  const live = fromStore(state);
  const target = document.body.appendChild(document.createElement("div"));
  shown = mount(ChatPanel, { target, props: { selected: null, currentSpace: "s1", spaces: [{ id: "s1", name: "Shop" }], get rooms() { return live.current; } } });
  flushSync();
  target.querySelector(".back").click();
  state.set([{ ...other, leads: "s1" }, { ...lead, leads: null }]);
  flushSync();
  expect(target.querySelector("header b").textContent).toBe("lead");
  expect(target.querySelector(".chat").classList.contains("is-listing"), "the user went back to the list").toBe(true);
  state.set([{ ...agentRoom("all", { terminal: 3 }) }, { ...other, leads: "s1" }]);
  flushSync();
  expect(target.querySelector("header b").textContent, "the one it opened is gone").toBe("other");
});

it("shows the button to choose or remove the orchestrator, with its pressed state", () => {
  const onLead = vi.fn();
  const spaces = [{ id: "s1", name: "Shop" }];
  const other = agentRoom("other", { leads: null, spaceId: "s1", terminal: 2, started: 5 });
  let view = show([other], { selected: other.key, currentSpace: "s1", spaces, onLead });
  const choose = buttonWith(view.target, "Elegir como orquestador de Shop");
  expect(choose).toBeDefined();
  expect(choose.getAttribute("aria-pressed")).toBe("false");
  choose.click();
  expect(onLead).toHaveBeenCalledWith("s1", [2, 5]);
  unmount(shown);
  shown = null;
  document.body.replaceChildren();

  const lead = agentRoom("lead", { leads: "s1", spaceId: "s1", terminal: 1, started: 5 });
  view = show([lead], { selected: lead.key, currentSpace: "s1", spaces, onLead });
  const remove = buttonWith(view.target, "Quitar como orquestador");
  expect(remove).toBeDefined();
  expect(remove.getAttribute("aria-pressed")).toBe("true");
  remove.click();
  expect(onLead).toHaveBeenLastCalledWith("s1", null);
});

it("says whether the agent listens and offers its terminal when it does not", () => {
  const onTerminal = vi.fn();
  const spaces = [{ id: "s1", name: "Shop" }];
  const talking = agentRoom("talking", { leads: null, listens: true, spaceId: "s1", terminal: 2, started: 5 });
  let view = show([talking], { selected: talking.key, currentSpace: "s1", spaces, onTerminal });
  expect(view.target.textContent).toContain("Escucha ahora");
  expect(view.target.textContent).not.toContain("No está escuchando: lo recibirá cuando revise sus mensajes");
  expect(buttonWith(view.target, "Ir a su terminal")).toBeUndefined();
  unmount(shown);
  shown = null;
  document.body.replaceChildren();

  const quiet = agentRoom("quiet", { leads: null, listens: false, spaceId: "s1", terminal: 3, started: 5 });
  view = show([quiet], { selected: quiet.key, currentSpace: "s1", spaces, onTerminal });
  expect(view.target.textContent).toContain("No está escuchando: lo recibirá cuando revise sus mensajes");
  expect(view.target.textContent).not.toContain("Escucha ahora");
  const terminal = buttonWith(view.target, "Ir a su terminal");
  expect(terminal).toBeDefined();
  terminal.click();
  expect(onTerminal).toHaveBeenCalledWith(3);
});

it("leaves the list of a narrow panel for a conversation that is asked for, not with each change of the focus", () => {
  const state = writable({ selected: "direct:1:5", target: null, focusTick: 0 });
  const live = fromStore(state);
  const lead = agentRoom("lead", { leads: "s1" });
  const props = { rooms: [lead], currentSpace: "s1", spaces: [{ id: "s1", name: "Shop" }], onTarget: () => {} };
  const target = document.body.appendChild(document.createElement("div"));
  shown = mount(ChatPanel, { target, props: { ...props, get selected() { return live.current.selected; }, get target() { return live.current.target; }, get focusTick() { return live.current.focusTick; } } });
  flushSync();
  const isListing = () => target.querySelector(".chat").classList.contains("is-listing");
  target.querySelector(".back").click();
  flushSync();
  expect(isListing()).toBe(true);
  state.update((now) => ({ ...now, focusTick: 1 }));
  flushSync();
  expect(isListing()).toBe(true);
  state.update((now) => ({ ...now, target: { number: null, tick: 1 } }));
  flushSync();
  expect(isListing()).toBe(false);
});

it("offers a guest neither to lead the Space nor a terminal that is not its own", () => {
  const members = [{ name: "tester", agent: null, guest: "tester", terminal: 1, started: 5, isOpen: true, space: "Shop", spaceId: "s1" }];
  const { target } = show([roomOf("tester", [], { members, listens: false })], { currentSpace: "s1", spaces: [{ id: "s1", name: "Shop" }] });
  expect(target.querySelectorAll("header .action")).toHaveLength(0);
  expect(target.querySelector("header").textContent).toContain("No está escuchando");
});

it("changes between this Space and all of them, and shows what the user was taken to", () => {
  const onView = vi.fn();
  const spaces = [{ id: "s1", name: "Shop" }, { id: "s2", name: "Api" }];
  const [here, there] = [agentRoom("here", { terminal: 1 }), agentRoom("there", { terminal: 2, spaceId: "s2" })];
  const listed = ({ target }) => [...target.querySelectorAll("nav .title")].map((one) => one.textContent);
  const pressed = ({ target }) => target.querySelector(".views [aria-pressed=true]").textContent;
  let view = show([here, { ...there, unread: 2 }], { currentSpace: "s1", spaces, onView });
  expect([listed(view), pressed(view)]).toEqual([["here"], "Este espacio"]);
  expect(view.target.querySelector(".views .unread").textContent).toBe("2");
  buttonWith(view.target, "Todos los espacios").click();
  expect(onView).toHaveBeenLastCalledWith("all", true);
  unmount(shown);
  document.body.replaceChildren();

  view = show([here, there], { selected: there.key, currentSpace: "s1", spaces, onView });
  expect([listed(view), pressed(view)]).toEqual([["here", "there"], "Todos los espacios"]);
  buttonWith(view.target, "Este espacio").click();
  expect(onView, "it is not in that view").toHaveBeenLastCalledWith(null, false);
});

it("says who each agent is, and asks for the orchestrator that is missing", () => {
  const onPickLead = vi.fn();
  const room = agentRoom("claude", { listens: true });
  Object.assign(room.members[0], { isNamed: false, tab: "Fix the login", space: "Shop" });
  const { target } = show([room], { currentSpace: "s1", spaces: [{ id: "s1", name: "Shop" }], onPickLead });
  const row = target.querySelector("nav .room");
  expect(row.textContent).toContain("Sin nombre");
  expect(row.textContent).toContain("claude, Shop, Fix the login");
  expect(row.querySelector(".ear").getAttribute("aria-label")).toBe("Escucha ahora");
  buttonWith(target, "Elegir orquestador").click();
  expect(onPickLead).toHaveBeenCalledWith([room.members[0]]);
});

it("keeps what ended folded, and asks before it clears", () => {
  const onClear = vi.fn();
  const live = roomOf("topic:api@s1", [said(1, { text: "**Done** with `a_b`" })], { kind: "topic", title: "#api", spaceId: "s1", spaceName: "Shop", followers: ["backend"], isOver: false });
  const old = { ...live, key: "topic:old", title: "#old", spaceId: null, spaceName: null, followers: [], isOver: true, endedBy: null };
  const gone = roomOf("gone", [said(2)], { room: null });
  const { target } = show([live, old, gone], { onClear });
  expect(target.querySelector("nav").textContent).toContain("Tema de Shop");
  expect(target.querySelector("nav").textContent).toContain("claude: Done with a_b");
  expect(target.querySelector("header").textContent).toContain("Lo siguen backend");
  target.querySelector("nav .clear").click();
  expect(onClear).toHaveBeenLastCalledWith([live]);
  expect(buttonWith(target, "Limpiar todos")).toBeUndefined();
  const fold = target.querySelector(".fold");
  expect([fold.textContent, fold.getAttribute("aria-expanded")]).toEqual(["Anteriores (2)", "false"]);
  fold.click();
  flushSync();
  expect(target.querySelector("nav").textContent).toContain("Tema global · Ya nadie lo sigue");
  buttonWith(target, "Limpiar todos").click();
  expect(onClear).toHaveBeenLastCalledWith([old, gone]);
});

it("stays in the list of a phone when the view changes, and keeps the view while the user chooses", () => {
  const spaces = [{ id: "s1", name: "Shop" }, { id: "s2", name: "Api" }];
  const [lead, there] = [agentRoom("lead", { leads: "s1", terminal: 1 }), agentRoom("there", { terminal: 2, spaceId: "s2" })];
  const state = writable({ selected: there.key, view: null });
  const live = fromStore(state);
  const onView = vi.fn((view, isKept) => state.update((now) => ({ view, selected: isKept ? now.selected : null })));
  const target = document.body.appendChild(document.createElement("div"));
  shown = mount(ChatPanel, { target, props: { rooms: [lead, there], currentSpace: "s1", spaces, onView, onSelect: (selected) => state.update((now) => ({ ...now, selected })), get selected() { return live.current.selected; }, get view() { return live.current.view; } } });
  flushSync();
  const pressed = () => target.querySelector(".views [aria-pressed=true]").textContent;
  target.querySelector(".back").click();
  flushSync();
  buttonWith(target, "Este espacio").click();
  flushSync();
  expect([pressed(), target.querySelector(".chat").classList.contains("is-listing")]).toEqual(["Este espacio", true]);
  state.set({ selected: there.key, view: null });
  flushSync();
  [...target.querySelectorAll("nav .room")].find((one) => one.textContent.includes("lead")).click();
  flushSync();
  expect(pressed(), "the list does not change under the pointer").toBe("Todos los espacios");
});

it("unfolds what ended for the conversation that is shown, and cuts a preview without marks", () => {
  const live = roomOf("live", [said(1, { text: `Intro **${"a".repeat(500)}** end` })]);
  const gone = roomOf("gone", [said(2)], { room: null });
  const state = writable("live");
  const current = fromStore(state);
  const target = document.body.appendChild(document.createElement("div"));
  shown = mount(ChatPanel, { target, props: { rooms: [live, gone], get selected() { return current.current; } } });
  flushSync();
  expect(target.querySelector("nav .room").textContent).not.toContain("**");
  const fold = () => target.querySelector(".fold");
  fold().click();
  flushSync();
  fold().click();
  flushSync();
  expect(fold().getAttribute("aria-expanded")).toBe("false");
  state.set("gone");
  flushSync();
  expect(fold().getAttribute("aria-expanded")).toBe("true");
});

it("quotes the message that is answered, and goes to it", () => {
  const onMessage = vi.fn();
  const asked = said(1, { from: "user", agent: null, isUser: true, text: "**Which** port?", heard: ["backend"], answeredBy: ["backend"] });
  const rooms = [roomOf("a", [said(2, { replyTo: 1 }), said(3, { replyTo: 9 })]), roomOf("b", [asked])];
  const { target } = show(rooms, { onMessage });
  const [quote, gone] = target.querySelectorAll(".quote");
  expect(quote.textContent).toBe("Tú: Which port?");
  quote.click();
  expect(onMessage).toHaveBeenCalledWith(1);
  expect([gone.tagName, gone.textContent]).toEqual(["P", "Responde a un mensaje que ya no está"]);
});

it("shows the state of the agent apart from the one of the message", () => {
  const room = agentRoom("backend", { listens: true });
  Object.assign(room, { messages: [said(1, { from: "user", agent: null, isUser: true, members: { "1:5": "backend" }, waiting: ["backend"] })] });
  Object.assign(room.members[0], { key: "1:5", state: "working" });
  const { target } = show([room]);
  expect(target.querySelector("header").textContent).toContain("Escucha ahora · claude, trabajando");
  expect(target.querySelector("nav .room").textContent).toContain("trabajando");
  expect(target.querySelector(".heard").textContent).toContain("En cola");
});
