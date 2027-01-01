// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { fromStore, writable } from "svelte/store";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke, listen: async () => () => {}, isWebMode: () => false, isTauriRuntime: () => true }));
vi.mock("@/icons/icons.js", () => ({ loadIcons: async () => {}, iconUrl: () => "" }));

import { setLang } from "@/lib/i18n.js";
import SkillsView from "@/skills/SkillsView.svelte";

const files = [
  { kind: "skill", scope: "space", name: "revisar", description: "Código para REVISAR", path: "/r/.agents/skills/revisar/SKILL.md" },
  { kind: "skill", scope: "space", name: "pruebas", description: "Escribe pruebas", path: "/r/.claude/skills/pruebas/SKILL.md" },
  { kind: "agent", scope: "space", name: "tester", description: "Corre pruebas", path: "/r/.agents/agents/tester.md" },
  { kind: "skill", scope: "user", name: "diario", description: "Notas del día", path: "/home/u/.agents/skills/diario/SKILL.md" },
  { kind: "agent", scope: "user", name: "revisor", description: "Revisa cambios", path: "/home/u/.codex/agents/revisor.md" },
];

let shown = null;

const deferred = () => {
  let resolve, reject;
  const promise = new Promise((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
};

const rowOf = (target, path) => [...target.querySelectorAll("button[data-path]")].find((b) => b.dataset.path === path) ?? null;
const rows = (target) => [...target.querySelectorAll("button[data-path]")];
const groupButton = (target, title) => [...target.querySelectorAll("button")].find((b) => b.textContent.includes(title)) ?? null;
const press = (element, key) => element.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));

function write(input, text) {
  input.value = text;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
}

function show(props = {}) {
  const target = document.body.appendChild(document.createElement("div"));
  const onOpen = props.onOpen ?? vi.fn();
  shown = mount(SkillsView, { target, props: { root: "/r", remoteHost: "prod", onOpen, ...props } });
  flushSync();
  return { target, onOpen };
}

function showReactive(rootStore, props = {}) {
  const current = fromStore(rootStore);
  const target = document.body.appendChild(document.createElement("div"));
  const onOpen = props.onOpen ?? vi.fn();
  shown = mount(SkillsView, { target, props: { get root() { return current.current; }, remoteHost: "prod", onOpen, ...props } });
  flushSync();
  return { target, onOpen };
}

async function showReady(props = {}) {
  const view = show(props);
  await vi.waitFor(() => expect(rows(view.target)).toHaveLength(files.length));
  return view;
}

beforeEach(() => {
  setLang("es");
  mocks.invoke.mockReset().mockImplementation(async (command) => (command === "agent_files" ? files.map((f) => ({ ...f })) : null));
});

afterEach(() => {
  if (shown) unmount(shown);
  shown = null;
  document.body.replaceChildren();
  setLang("es");
});

it("asks for the files of the root and host when mounted", async () => {
  show();
  await vi.waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("agent_files", { root: "/r", host: "prod" }));
});

it("shows each group with its title, count and aria-expanded, and rows with name, description and tooltip", async () => {
  const { target } = await showReady();
  const groups = [
    ["Skills del espacio", 2, ["revisar", "pruebas"]],
    ["Agentes del espacio", 1, ["tester"]],
    ["Tus skills", 1, ["diario"]],
    ["Tus agentes", 1, ["revisor"]],
  ];
  for (const [title, count, names] of groups) {
    const button = groupButton(target, title);
    expect(button, title).toBeTruthy();
    expect(button.textContent).toContain(title);
    expect(button.textContent).toContain(String(count));
    expect(button.getAttribute("aria-expanded")).toBe("true");
    for (const name of names) expect(rowOf(target, files.find((f) => f.name === name).path), name).not.toBeNull();
  }
  expect(rows(target)).toHaveLength(files.length);
  for (const file of files) {
    const row = rowOf(target, file.path);
    expect(row.tagName).toBe("BUTTON");
    expect(row.textContent).toContain(file.name);
    expect(row.textContent).toContain(file.description);
    expect(row.getAttribute("title")).toContain(file.description);
    expect(row.getAttribute("title")).toContain(file.path);
  }
});

it("folds a group on click, keeping its count, and opens it again", async () => {
  const { target } = await showReady();
  const first = files[0];
  groupButton(target, "Skills del espacio").click();
  flushSync();
  expect(groupButton(target, "Skills del espacio").getAttribute("aria-expanded")).toBe("false");
  expect(rowOf(target, first.path)).toBeNull();
  expect(rowOf(target, files[2].path)).not.toBeNull();
  expect(groupButton(target, "Skills del espacio").textContent).toContain("Skills del espacio");
  expect(groupButton(target, "Skills del espacio").textContent).toContain("2");

  groupButton(target, "Skills del espacio").click();
  flushSync();
  expect(groupButton(target, "Skills del espacio").getAttribute("aria-expanded")).toBe("true");
  expect(rowOf(target, first.path)).not.toBeNull();
});

it("opens a row with its path", async () => {
  const { target, onOpen } = await showReady();
  rowOf(target, files[0].path).click();
  flushSync();
  expect(onOpen).toHaveBeenCalledTimes(1);
  expect(onOpen).toHaveBeenCalledWith(files[0].path);
});

it("filters by name and description and updates the counts, even in a folded group", async () => {
  const { target } = await showReady();
  const input = target.querySelector("input");
  groupButton(target, "Skills del espacio").click();
  flushSync();
  expect(groupButton(target, "Skills del espacio").getAttribute("aria-expanded")).toBe("false");

  write(input, "revisar codigo");
  await vi.waitFor(() => expect(rows(target).map((r) => r.dataset.path)).toEqual([files[0].path]));
  const group = groupButton(target, "Skills del espacio");
  expect(group).not.toBeNull();
  expect(group.textContent).toContain("1");
  expect(group.textContent).not.toContain("2");
  expect(groupButton(target, "Agentes del espacio")).toBeNull();
  expect(groupButton(target, "Tus skills")).toBeNull();
  expect(groupButton(target, "Tus agentes")).toBeNull();
});

it("says there are no results when nothing matches", async () => {
  const { target } = await showReady();
  const input = target.querySelector("input");
  write(input, "zzzz");
  await vi.waitFor(() => expect(target.textContent).toContain("Sin resultados"));
  expect(rows(target)).toHaveLength(0);
});

it("moves with arrows from the field to the rows, between them and back to the field", async () => {
  const { target } = await showReady();
  const input = target.querySelector("input");
  input.focus();
  flushSync();

  press(input, "ArrowDown");
  flushSync();
  expect(document.activeElement).toBe(rowOf(target, files[0].path));
  for (let i = 1; i < files.length; i++) {
    press(document.activeElement, "ArrowDown");
    flushSync();
    expect(document.activeElement).toBe(rowOf(target, files[i].path));
  }
  for (let i = files.length - 2; i >= 0; i--) {
    press(document.activeElement, "ArrowUp");
    flushSync();
    expect(document.activeElement).toBe(rowOf(target, files[i].path));
  }
  press(document.activeElement, "ArrowUp");
  flushSync();
  expect(document.activeElement).toBe(input);
});

it("clears with Escape in the field without the event reaching the window", async () => {
  const { target } = await showReady();
  const input = target.querySelector("input");
  write(input, "revisar codigo");
  await vi.waitFor(() => expect(rows(target)).toHaveLength(1));

  const reached = vi.fn();
  window.addEventListener("keydown", reached);
  try {
    press(input, "Escape");
    flushSync();
  } finally {
    window.removeEventListener("keydown", reached);
  }
  expect(input.value).toBe("");
  expect(reached).not.toHaveBeenCalled();
  await vi.waitFor(() => expect(rows(target)).toHaveLength(files.length));
});

it("shows the empty message when there are no files", async () => {
  mocks.invoke.mockResolvedValueOnce([]);
  const { target } = show();
  await vi.waitFor(() => expect(target.textContent).toContain("No hay skills ni agentes en este espacio ni en tu carpeta personal"));
  expect(rows(target)).toHaveLength(0);
});

it("shows the error and retries when a button asks again", async () => {
  mocks.invoke.mockRejectedValueOnce("boom");
  const { target } = show();
  await vi.waitFor(() => expect(target.textContent).toContain("boom"));
  const retry = [...target.querySelectorAll("button")].find((b) => b.textContent.includes("Reintentar"));
  expect(retry).toBeTruthy();

  const before = mocks.invoke.mock.calls.length;
  retry.click();
  flushSync();
  await vi.waitFor(() => expect(mocks.invoke.mock.calls.length).toBe(before + 1));
  await vi.waitFor(() => expect(rows(target)).toHaveLength(files.length));
});

it("does not show the late answer of a root that changed", async () => {
  const first = deferred();
  const second = deferred();
  mocks.invoke.mockImplementationOnce(() => first.promise).mockImplementationOnce(() => second.promise);
  const root = writable("/a");
  const { target } = showReactive(root);
  await vi.waitFor(() => expect(mocks.invoke).toHaveBeenCalledTimes(1));
  expect(mocks.invoke).toHaveBeenCalledWith("agent_files", { root: "/a", host: "prod" });

  root.set("/b");
  flushSync();
  await vi.waitFor(() => expect(mocks.invoke).toHaveBeenCalledTimes(2));
  expect(mocks.invoke).toHaveBeenLastCalledWith("agent_files", { root: "/b", host: "prod" });

  const other = { kind: "skill", scope: "space", name: "otro", description: "Otro", path: "/b/otro/SKILL.md" };
  second.resolve([other]);
  await vi.waitFor(() => expect(rowOf(target, other.path)).not.toBeNull());

  first.resolve(files);
  await new Promise((resolve) => setTimeout(resolve, 0));
  flushSync();
  expect(rowOf(target, files[0].path)).toBeNull();
  expect(rowOf(target, other.path)).not.toBeNull();
});

it("reads again on window focus, keeping the old list meanwhile and if that time fails", async () => {
  const { target } = await showReady();
  const second = deferred();
  mocks.invoke.mockImplementationOnce(() => second.promise);
  const before = mocks.invoke.mock.calls.length;

  window.dispatchEvent(new Event("focus"));
  flushSync();
  await vi.waitFor(() => expect(mocks.invoke.mock.calls.length).toBe(before + 1));
  expect(mocks.invoke).toHaveBeenLastCalledWith("agent_files", { root: "/r", host: "prod" });
  expect(rowOf(target, files[0].path)).not.toBeNull();

  second.reject("boom");
  await new Promise((resolve) => setTimeout(resolve, 0));
  flushSync();
  expect(rowOf(target, files[0].path)).not.toBeNull();
});

it("does not read again on window focus after it is unmounted", async () => {
  const { target } = await showReady();
  const before = mocks.invoke.mock.calls.length;
  unmount(shown);
  shown = null;
  target.remove();

  window.dispatchEvent(new Event("focus"));
  flushSync();
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(mocks.invoke.mock.calls.length).toBe(before);
});

it("shows the error of another Space, never the files of the one before", async () => {
  const root = writable("/r");
  const { target } = showReactive(root);
  await vi.waitFor(() => expect(rows(target)).toHaveLength(files.length));
  const second = deferred();
  mocks.invoke.mockImplementationOnce(() => second.promise);
  root.set("/b");
  flushSync();
  expect(rows(target)).toHaveLength(0);
  second.reject("boom");
  await vi.waitFor(() => expect(target.textContent).toContain("boom"));
});

it("leaves the keyboard where it is when it is shown", async () => {
  const other = document.body.appendChild(document.createElement("input"));
  other.focus();
  await showReady();
  expect(document.activeElement).toBe(other);
  shown.focus();
  expect(document.activeElement.getAttribute("aria-label")).toBe("Filtrar skills y agentes");
});

it("does not read again when the Space changes and its folder does not", async () => {
  const space = writable({ cwd: "/r" });
  const current = fromStore(space);
  const target = document.body.appendChild(document.createElement("div"));
  shown = mount(SkillsView, { target, props: { get root() { return current.current.cwd; }, remoteHost: null, onOpen: vi.fn() } });
  await vi.waitFor(() => expect(rows(target)).toHaveLength(files.length));
  const calls = mocks.invoke.mock.calls.length;
  space.set({ cwd: "/r" });
  flushSync();
  expect(mocks.invoke.mock.calls.length).toBe(calls);
  expect(rows(target)).toHaveLength(files.length);
});

it("opens with Enter once, without the click that forgets Ctrl", async () => {
  const { target, onOpen } = await showReady();
  const press = new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true });
  rows(target)[0].dispatchEvent(press);
  expect(onOpen).toHaveBeenCalledTimes(1);
  expect(press.defaultPrevented).toBe(true);
});
