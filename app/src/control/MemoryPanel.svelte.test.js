// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => {
  // Not UTC, to tell a local time from the one that is saved.
  const zone = process.env.TZ;
  process.env.TZ = "America/Bogota";
  return { invoke: vi.fn(), zone };
});
afterAll(() => {
  if (mocks.zone === undefined) delete process.env.TZ;
  else process.env.TZ = mocks.zone;
});
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke, isWebMode: () => false, isTauriRuntime: () => true, listen: async () => () => {} }));
import MemoryPanel from "@/control/MemoryPanel.svelte";

const space = { id: "w1", name: "One", folder: "/w" };
const entry = (name, more = {}) => ({ name, about: `about ${name}`, by: null, state: null, at: 1, broken: false, ...more });
let contents;
let projects;
let texts;
let shown;
/** The properties of the panel, to change them while it is shown. */
let current;

beforeEach(() => {
  projects = [];
  contents = { plans: [], topics: [entry("api"), entry("ui")], decisions: [entry("0001", { by: "claude" })], moreDecisions: 3, tasks: [entry("T1", { state: "doing", by: "codex" })], conversations: [], moreConversations: 0, archived: [], moreArchived: 0 };
  texts = { api: "See ![The menu](assets/the menu.png) and [Video: x](assets/x.mp4)", ui: "The **ui**" };
  mocks.invoke.mockReset().mockImplementation(async (command, { kind, name }) => {
    if (command === "project_docs") return projects;
    if (command === "space_memory_contents") return contents;
    if (command === "space_memory_picture") return new Uint8Array([1, 2]);
    if (kind === "topic") return { path: `/m/memory/${name}.carpi`, at: 1, data: { text: texts[name], cut: false, isNote: true } };
    if (kind === "task") return { path: "/m/tasks/T1.json", at: 1, data: { text: "Do it", state: "doing", by: { agent: "codex" } } };
    return { path: "/m/decisions/0001.md", at: 1, data: { title: "about 0001", by: "claude", text: "why" } };
  });
});
afterEach(async () => {
  await unmount(shown);
  document.body.replaceChildren();
});

const project = (more = {}) => ({ repo: "/w", root: "/w", folder: ".docs", ownFolder: null, place: "repo", chosen: null, exists: true, problem: null, files: [{ path: ".docs/api.md", title: "The API" }], more: 0, ...more });

const settle = async () => {
  for (let i = 0; i < 12; i++) await Promise.resolve();
  await new Promise((done) => setTimeout(done));
  flushSync();
};
const show = async (props = {}) => {
  const all = $state({ space, onSelect: () => {}, ...props });
  current = all;
  shown = mount(MemoryPanel, { target: document.body, props: all });
  await settle();

};
const calls = (command) => mocks.invoke.mock.calls.filter(([name]) => name === command);
const text = (selector) => document.querySelector(selector)?.textContent ?? "";

it("lists everything and shows a topic with its pictures", async () => {
  const onNotice = vi.fn();
  await show({ onNotice });
  expect([...document.querySelectorAll("nav .title")].map((one) => one.textContent)).toEqual(["api", "ui", "about 0001", "about T1"]);
  expect(text("nav")).toContain("codex");
  expect(calls("space_memory_picture")[0][1]).toEqual({ space, topic: "api", name: "the menu.png", archived: false });
  expect(document.querySelector(".content img").src).toMatch(/^blob:/);
  document.querySelector(".content a").click();
  expect(onNotice).toHaveBeenCalledOnce();
});

it("gives the pictures back when it goes away", async () => {
  const revoke = vi.spyOn(URL, "revokeObjectURL");
  await show();
  const { src } = document.querySelector(".content img");
  await unmount(shown);
  flushSync();
  expect(revoke).toHaveBeenCalledWith(src);
  shown = mount(MemoryPanel, { target: document.body, props: { space: null } });
});

it("only offers to edit a topic where there is a note editor", async () => {
  await show({ canEdit: false });
  expect(document.querySelector("header .action-text")).toBeNull();
  await unmount(shown);
  const onOpen = vi.fn();
  await show({ canEdit: true, onOpen });
  document.querySelector("header .action:has(.action-text)").click();
  expect(onOpen).toHaveBeenCalledWith("/m/memory/api.carpi", "topic");
});

it("shows what was chosen, and tells the choice", async () => {
  const onSelect = vi.fn();
  await show({ selected: { kind: "task", name: "T1" }, onSelect });
  expect(text(".content")).toContain("Do it");
  document.querySelectorAll("nav .entry")[1].click();
  expect(onSelect).toHaveBeenCalledWith({ kind: "topic", name: "ui" });
});

it("shows every kind, also without anything, with what it is for", async () => {
  contents = { plans: [], topics: [], decisions: [], moreDecisions: 0, tasks: [], conversations: [], moreConversations: 0, archived: [], moreArchived: 0 };
  await show();
  expect([...document.querySelectorAll("nav h3")].map((one) => one.textContent)).toEqual(["Planes 0", "Temas 0", "Decisiones 0", "Tareas 0", "Resultados 0"]);
  expect(document.querySelectorAll("nav .about")).toHaveLength(5);
  expect(document.querySelectorAll("nav .none")).toHaveLength(5);
});

it("shows the results in the time of the user, without the empty ones", async () => {
  contents.conversations = [entry("c-1", { about: "Red panda", by: "agy" })];
  const at = "2026-01-01T10:00:00Z";
  const plain = mocks.invoke.getMockImplementation();
  const results = [{ at: "some day", summary: "Before" }, { at, summary: "Red panda" }, { at, summary: "" }];
  mocks.invoke.mockImplementation((command, args) => (args.kind === "conversation" ? Promise.resolve({ path: "/m/sessions/c-1.json", at: 1, data: { results } }) : plain(command, args)));
  await show({ selected: { kind: "conversation", name: "c-1" } });
  expect(text("nav [aria-current]")).toMatch(/Red panda.*agy/);
  expect(document.querySelectorAll(".content article")).toHaveLength(2);
  expect(text(".content .meta")).toContain("05:00");
  expect(text(".content")).toContain("some day");
});

it("changes from one kind of thing to another, and never shows one under the name of another", async () => {
  contents.conversations = [entry("c-1", { by: "claude" })];
  const plain = mocks.invoke.getMockImplementation();
  const waiting = [];
  mocks.invoke.mockImplementation((command, args) => {
    if (command === "project_docs") return Promise.resolve([]);
    if (args.kind === "conversation") return Promise.resolve({ path: "/m/sessions/c-1.json", at: 1, data: { results: [{ at: "2027-01-01T10:00:00Z", summary: "All done", files: ["a.js"] }] } });
    return args.space.id === "w1" && args.name === "api" ? new Promise((done) => waiting.push(() => done(plain(command, args)))) : plain(command, args);
  });
  await show({ selected: { kind: "conversation", name: "c-1" } });
  expect(text(".content")).toContain("All done");
  current.selected = { kind: "topic", name: "api" };
  await settle();
  expect(text(".content")).not.toContain("All done");
  current.selected = { kind: "topic", name: "ui" };
  await settle();
  waiting.forEach((done) => done());
  await settle();
  expect(text(".content")).toContain("The ui");

  current.selected = { kind: "topic", name: "api" };
  await settle();
  texts.api = "of the other Space";
  current.space = { ...space, id: "w2" };
  await settle();
  texts.api = "of the first one";
  waiting.forEach((done) => done());
  await settle();
  expect(text(".content")).toContain("of the other Space");
});

it("reads again what changed, once however many times it is told", async () => {
  await show({ news: {} });
  const content = document.querySelector(".content");
  const before = calls("space_memory_contents").length;
  texts.api = "changed";
  contents = { ...contents, topics: [entry("api", { at: 2 })] };
  current.news = {};
  flushSync();
  for (let i = 0; i < 5; i++) {
    current.news = {};
    flushSync();
  }
  await settle();
  expect(calls("space_memory_contents").length - before).toBe(2);
  expect(text(".content")).toContain("changed");
  expect(document.querySelector(".content")).toBe(content);
});

it("leaves the list when something is chosen from outside", async () => {
  await show();
  expect(document.querySelector(".memory").className).toContain("is-listing");
  current.selected = { kind: "topic", name: "ui" };
  await settle();
  expect(document.querySelector(".memory").className).not.toContain("is-listing");
});

it("watches while it is shown, and asks for nothing of a Space of another machine", async () => {
  const stop = vi.fn();
  const onWatch = vi.fn(() => stop);
  await show({ onWatch });
  expect(onWatch).toHaveBeenCalledOnce();
  await unmount(shown);
  flushSync();
  expect(stop).toHaveBeenCalledOnce();
  mocks.invoke.mockClear();
  await show({ space: null, onWatch });
  expect(onWatch).toHaveBeenCalledOnce();
  expect(mocks.invoke).not.toHaveBeenCalled();
});

it("shows the last reason when something broken changes", async () => {
  let why = "one";
  const plain = mocks.invoke.getMockImplementation();
  mocks.invoke.mockImplementation((command, args) => (command === "space_memory_show" ? Promise.reject(why) : plain(command, args)));
  await show({ news: {} });
  expect(text(".content")).toContain("one");
  why = "two";
  contents = { ...contents };
  current.news = {};
  await settle();
  expect(text(".content")).toContain("two");
});

it("says why the memory cannot be read", async () => {
  mocks.invoke.mockRejectedValue("git no está instalado");
  await show();
  expect(text("[role=alert]")).toBe("git no está instalado");
});

it("says where the documentation of a project is, opens it and takes a topic there", async () => {
  projects = [project(), project({ repo: "/x", root: "/x", place: "capy", files: [] })];
  const [onOpenPath, onChooseDocs, onMoveTopic] = [vi.fn(), vi.fn(), vi.fn()];
  await show({ foldersOf: async () => ["/w", "/x"], onOpenPath, onChooseDocs, onMoveTopic });
  expect(calls("project_docs")[0][1]).toEqual({ folders: ["/w", "/x"] });
  expect([...document.querySelectorAll("summary")].map((one) => one.textContent)).toEqual(["w En .docs/, con el repositorio", "x En los temas de abajo"]);
  document.querySelector("nav details button[title='.docs/api.md']").click();
  expect(onOpenPath).toHaveBeenCalledWith("/w/.docs/api.md");
  const input = document.querySelector("nav details input");
  const write = (text) => {
    input.value = text;
    input.dispatchEvent(new Event("change", { bubbles: true }));
    flushSync();
  };
  write("../out");
  expect([onChooseDocs.mock.calls.length, input.getAttribute("aria-invalid")]).toEqual([0, "true"]);
  write("docs");
  expect(onChooseDocs).toHaveBeenCalledWith("/w", { docsFolder: "docs" });
  // Before the list tells the folder.
  document.querySelector("nav details .choice button").click();
  await settle();
  [...document.querySelectorAll("[role=option], .popup button, .popup .item")].find((one) => one.textContent.includes("En el repositorio")).click();
  expect(onChooseDocs).toHaveBeenLastCalledWith("/w", { docs: "repo", docsFolder: "docs" });
  const move = [...document.querySelectorAll("header .action")].filter((one) => one.title.startsWith("Pasar a"));
  expect(move.map((one) => one.title), "only to a project that has it in its repository").toEqual(["Pasar a w/.docs"]);
  move[0].click();
  expect(onMoveTopic).toHaveBeenCalledWith("api", projects[0]);
});

it("does not offer the projects of one Space to the topics of another", async () => {
  projects = [project()];
  await show({ foldersOf: async () => ["/w"] });
  expect(document.querySelectorAll("nav details")).toHaveLength(1);
  mocks.invoke.mockImplementation((command) => (command === "project_docs" ? new Promise(() => {}) : Promise.resolve(command === "space_memory_contents" ? contents : { path: "/m/api.carpi", at: 1, data: { text: "x", isNote: true } })));
  current.space = { ...space, id: "w2" };
  flushSync();
  await settle();
  expect(document.querySelectorAll("nav details")).toHaveLength(0);
});

const action = (label) => document.querySelector(`header [aria-label^="${label}"], .own [aria-label^="${label}"]`);

it("archives, and deletes only after the user confirms, with a way back", async () => {
  contents.archived = [{ ...entry("0002"), kind: "decision" }];
  const [onSelect, onAsk] = [vi.fn((selected) => (current.selected = selected)), vi.fn()];
  await show({ onSelect, onAsk });
  action("Archivar").click();
  await settle();
  expect(calls("space_memory_archive")[0][1]).toEqual({ space, kind: "topic", name: "api", restore: false });
  expect(onSelect).toHaveBeenLastCalledWith({ kind: "topic", name: "api", archived: true });

  document.querySelector(".archived button").click();
  await settle();
  expect(calls("space_memory_show").at(-1)[1]).toEqual({ space, kind: "decision", name: "0002", archived: true });
  expect(action("Restaurar")).not.toBe(null);
  action("Eliminar").click();
  await settle();
  expect(calls("space_memory_delete")).toEqual([]);
  expect(onAsk.mock.calls[0][0].detail).toContain("historial de git");
  await onAsk.mock.calls[0][0].run();
  await settle();
  const args = { space, kind: "decision", name: "0002", archived: true };
  expect(calls("space_memory_delete")[0][1]).toEqual({ ...args, undo: false });
  document.querySelector(".deleted button").click();
  await settle();
  expect(calls("space_memory_delete")[1][1]).toEqual({ ...args, undo: true });
  expect(document.querySelector(".deleted")).toBe(null);
});

it("shows the earlier versions of the instructions and goes back to one", async () => {
  const usual = mocks.invoke.getMockImplementation();
  mocks.invoke.mockImplementation(async (command, args) => {
    if (command === "space_memory_versions") return [{ commit: "b", at: 2, by: null }, { commit: "a", at: 1, by: "claude" }];
    if (command === "space_memory_version") return `text of ${args.commit}`;
    return usual(command, args);
  });
  const onAsk = vi.fn();
  await show({ onAsk });
  action("Versiones anteriores de tus").click();
  await settle();
  expect(calls("space_memory_versions")[0][1]).toEqual({ space, kind: "instructions", name: "" });
  expect(text(".content")).toContain("text of b");
  expect(document.querySelector(".main"), "it is the one of now").toBe(null);
  document.querySelectorAll("section li button")[1].click();
  await settle();
  expect(text(".content")).toContain("text of a");
  document.querySelector(".main").click();
  await onAsk.mock.calls[0][0].run();
  await settle();
  expect(calls("space_memory_go_back")[0][1]).toEqual({ space, kind: "instructions", name: "", commit: "a" });
  expect(document.querySelector("header .heading b").textContent).toBe("api");
});

it("does not offer in another Space to bring back what was deleted in this one", async () => {
  const usual = mocks.invoke.getMockImplementation();
  let finish;
  mocks.invoke.mockImplementation((command, args) => (command === "space_memory_delete" ? new Promise((done) => (finish = done)) : usual(command, args)));
  const onAsk = vi.fn();
  await show({ onAsk });
  action("Eliminar").click();
  onAsk.mock.calls[0][0].run();
  await settle();
  expect(action("Eliminar").disabled).toBe(true);
  current.space = { ...space, id: "w2" };
  await settle();
  finish();
  await settle();
  expect(document.querySelector(".deleted")).toBe(null);
  expect(action("Eliminar").disabled).toBe(false);
});

it("shows a plan with what comes next, and a task with how it goes", async () => {
  contents.plans = [entry("hub", { about: "Write it", state: "active" })];
  const usual = mocks.invoke.getMockImplementation();
  mocks.invoke.mockImplementation(async (command, args) => {
    if (args.kind === "plan") return { path: "/m/plans/hub.md", at: 1, data: { text: "Free text", next: "Write it", state: "active", by: "claude" } };
    if (args.kind === "task") return { path: "/m/tasks/T1.json", at: 1, data: { text: "Do it", state: "doing", by: { agent: "codex" }, plan: "hub", after: ["T3"], branch: "feat/x", steps: [{ text: "one", done: true }, { text: "two" }], result: "Fine" } };
    return usual(command, args);
  });
  await show({ selected: { kind: "plan", name: "hub" } });
  expect(text("nav [aria-current]")).toContain("En curso · Write it");
  expect(text(".content")).toMatch(/Qué sigue: Write it.*Free text/s);
  contents.tasks = [entry("T1", { about: "Do it", state: "doing" })];
  current.progress = { T1: { percent: 50, text: "two" } };
  current.news = { id: "w1", signals: ["x"], events: [{}] };
  await settle();
  current.selected = { kind: "task", name: "T1" };
  await settle();
  expect(text("nav [aria-current]")).toContain("50 %");
  expect(document.querySelector("[role=progressbar]").getAttribute("aria-valuenow")).toBe("50");
  const said = text(".content");
  for (const part of ["Plan: hub", "Después de: T3", "Rama: feat/x", "Fine"]) expect(said).toContain(part);
  expect([...document.querySelectorAll(".content li")].map((one) => one.classList.contains("done"))).toEqual([true, false]);
});
