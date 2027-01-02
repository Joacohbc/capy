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
  {
    kind: "skill", scope: "space", name: "revisar", description: "Código para REVISAR", path: "/r/.agents/skills/revisar/SKILL.md",
    readers: [
      { agent: "codex", folder: ".agents/skills" },
      { agent: "agy", folder: ".agents/skills" },
      { agent: "opencode", folder: ".agents/skills" },
    ],
  },
  {
    kind: "skill", scope: "space", name: "pruebas", description: "Escribe pruebas", path: "/r/.claude/skills/pruebas/SKILL.md",
    readers: [
      { agent: "claude", folder: ".claude/skills" },
      { agent: "opencode", folder: ".claude/skills" },
    ],
  },
  {
    kind: "agent", scope: "space", name: "tester", description: "Corre pruebas", path: "/r/.agents/agents/tester.md",
    readers: [{ agent: "agy", folder: ".agents/agents" }],
  },
  {
    kind: "skill", scope: "user", name: "diario", description: "Notas del día", path: "/home/u/.agents/skills/diario/SKILL.md",
    readers: [
      { agent: "codex", folder: ".agents/skills" },
      { agent: "agy", folder: ".agents/skills" },
      { agent: "opencode", folder: ".agents/skills" },
    ],
  },
  {
    kind: "agent", scope: "user", name: "revisor", description: "Revisa cambios", path: "/home/u/.codex/agents/revisor.md",
    readers: [{ agent: "codex", folder: ".codex/agents" }],
  },
];

const AGENT_LABELS = { claude: "Claude Code", codex: "Codex", agy: "Antigravity", opencode: "OpenCode" };

let shown = null;

const deferred = () => {
  let resolve, reject;
  const promise = new Promise((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
};

const rowOf = (target, path) => [...target.querySelectorAll("button[data-path]")].find((b) => b.dataset.path === path) ?? null;
const rows = (target) => [...target.querySelectorAll("button[data-path]")];
const groupButton = (target, title) => [...target.querySelectorAll("button")].find((b) => b.textContent.includes(title)) ?? null;
const agentFilter = (target, agent) => [...target.querySelectorAll("button[data-agent-filter]")].find((b) => b.getAttribute("data-agent-filter") === agent) ?? null;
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
    ["Skills de esta carpeta", 2, ["revisar", "pruebas"]],
    ["Agentes de esta carpeta", 1, ["tester"]],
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
  groupButton(target, "Skills de esta carpeta").click();
  flushSync();
  expect(groupButton(target, "Skills de esta carpeta").getAttribute("aria-expanded")).toBe("false");
  expect(rowOf(target, first.path)).toBeNull();
  expect(rowOf(target, files[2].path)).not.toBeNull();
  expect(groupButton(target, "Skills de esta carpeta").textContent).toContain("Skills de esta carpeta");
  expect(groupButton(target, "Skills de esta carpeta").textContent).toContain("2");

  groupButton(target, "Skills de esta carpeta").click();
  flushSync();
  expect(groupButton(target, "Skills de esta carpeta").getAttribute("aria-expanded")).toBe("true");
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
  groupButton(target, "Skills de esta carpeta").click();
  flushSync();
  expect(groupButton(target, "Skills de esta carpeta").getAttribute("aria-expanded")).toBe("false");

  write(input, "revisar codigo");
  await vi.waitFor(() => expect(rows(target).map((r) => r.dataset.path)).toEqual([files[0].path]));
  const group = groupButton(target, "Skills de esta carpeta");
  expect(group).not.toBeNull();
  expect(group.textContent).toContain("1");
  expect(group.textContent).not.toContain("2");
  expect(groupButton(target, "Agentes de esta carpeta")).toBeNull();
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
  await vi.waitFor(() => expect(target.textContent).toContain("No hay skills ni agentes en esta carpeta ni en tu carpeta personal"));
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

it("shows one icon per reader on the row, with the agent label and its folders in the title", async () => {
  const { target } = await showReady();
  const file = files.find((f) => f.path === "/r/.claude/skills/pruebas/SKILL.md");
  const row = rowOf(target, file.path);
  const icons = [...row.querySelectorAll("img[data-agent]")];
  expect(icons).toHaveLength(2);
  const readers = [
    { agent: "claude", folders: [".claude/skills"] },
    { agent: "opencode", folders: [".claude/skills"] },
  ];
  for (const reader of readers) {
    const icon = icons.find((img) => img.getAttribute("data-agent") === reader.agent);
    expect(icon, reader.agent).toBeTruthy();
    const title = icon.getAttribute("title") ?? "";
    expect(title).toContain(AGENT_LABELS[reader.agent]);
    for (const folder of reader.folders) expect(title).toContain(folder);
  }
});

it("tells the agents of a row to a screen reader in its text or aria-label", async () => {
  const { target } = await showReady();
  const row = rowOf(target, "/r/.claude/skills/pruebas/SKILL.md");
  const accessible = `${row.getAttribute("aria-label") ?? ""} ${row.textContent}`;
  expect(accessible).toContain("Claude Code");
  expect(accessible).toContain("OpenCode");
  expect(row.getAttribute("aria-label")).toMatch(/^Skill\. /);
  expect(rowOf(target, "/r/.agents/agents/tester.md").getAttribute("aria-label")).toMatch(/^Subagente\. /);
});

it("filters by one agent with buttons over the list, keeping aria-pressed", async () => {
  const { target } = await showReady();
  const buttons = [...target.querySelectorAll("button[data-agent-filter]")];
  expect(buttons.map((b) => b.getAttribute("data-agent-filter"))).toEqual(["claude", "codex", "agy", "opencode"]);
  for (const button of buttons) expect(button.getAttribute("aria-pressed")).toBe("false");

  agentFilter(target, "codex").click();
  flushSync();
  const codexPaths = files
    .filter((f) => f.readers.some((r) => r.agent === "codex"))
    .map((f) => f.path)
    .sort();
  await vi.waitFor(() => expect(rows(target).map((r) => r.dataset.path).sort()).toEqual(codexPaths));
  expect(agentFilter(target, "codex").getAttribute("aria-pressed")).toBe("true");

  agentFilter(target, "codex").click();
  flushSync();
  await vi.waitFor(() => expect(rows(target)).toHaveLength(files.length));
  expect(agentFilter(target, "codex").getAttribute("aria-pressed")).toBe("false");
});

it("combines the agent filter with the text query and says when nothing matches", async () => {
  const { target } = await showReady();
  const input = target.querySelector("input");
  const codex = agentFilter(target, "codex");
  expect(codex).toBeTruthy();
  codex.click();
  flushSync();

  write(input, "diario");
  await vi.waitFor(() => expect(rows(target).map((r) => r.dataset.path)).toEqual(["/home/u/.agents/skills/diario/SKILL.md"]));

  write(input, "pruebas");
  await vi.waitFor(() => expect(target.textContent).toContain("Sin resultados"));
  expect(rows(target)).toHaveLength(0);
});

it("drops an agent filter when the list read again on focus has no files of that agent", async () => {
  const { target } = await showReady();
  const codex = agentFilter(target, "codex");
  expect(codex).toBeTruthy();
  codex.click();
  flushSync();
  expect(rows(target)).toHaveLength(files.filter((f) => f.readers.some((r) => r.agent === "codex")).length);

  const withoutCodex = files
    .filter((f) => !f.readers.some((r) => r.agent === "codex"))
    .map((f) => ({ ...f }));
  mocks.invoke.mockImplementationOnce(async () => withoutCodex);
  window.dispatchEvent(new Event("focus"));
  flushSync();
  await vi.waitFor(() => expect(rows(target).map((r) => r.dataset.path).sort()).toEqual(
    withoutCodex.map((f) => f.path).sort(),
  ));

  mocks.invoke.mockImplementationOnce(async () => files.map((f) => ({ ...f })));
  window.dispatchEvent(new Event("focus"));
  flushSync();
  await vi.waitFor(() => expect(rows(target)).toHaveLength(files.length));
});

it("shows bundled files in a folded group that opens on click and filters with the query", async () => {
  const bundledSkill = {
    kind: "skill",
    scope: "bundled",
    name: "incluida",
    description: "Habilidad incluida",
    path: "/home/u/.gemini/antigravity-cli/builtin/skills/incluida/SKILL.md",
    readers: [{ agent: "agy", folder: ".gemini/antigravity-cli/builtin/skills" }],
  };
  const bundledAgent = {
    kind: "agent",
    scope: "bundled",
    name: "incluido",
    description: "Agente incluido",
    path: "/home/u/.gemini/antigravity-cli/builtin/agents/incluido.md",
    readers: [{ agent: "agy", folder: ".gemini/antigravity-cli/builtin/agents" }],
  };
  mocks.invoke.mockImplementationOnce(async () => [...files.map((f) => ({ ...f })), bundledSkill, bundledAgent]);
  const { target } = show();
  await vi.waitFor(() => expect(rows(target)).toHaveLength(files.length));

  const title = "Incluidas con los agentes";
  const head = groupButton(target, title);
  expect(head).toBeTruthy();
  expect(head.getAttribute("aria-expanded")).toBe("false");
  expect(head.textContent).toContain("2");
  expect(rowOf(target, bundledSkill.path)).toBeNull();
  expect(rowOf(target, bundledAgent.path)).toBeNull();

  head.click();
  flushSync();
  expect(groupButton(target, title).getAttribute("aria-expanded")).toBe("true");
  expect(rowOf(target, bundledSkill.path)).not.toBeNull();
  expect(rowOf(target, bundledAgent.path)).not.toBeNull();

  groupButton(target, title).click();
  flushSync();
  expect(rowOf(target, bundledSkill.path)).toBeNull();

  const input = target.querySelector("input");
  write(input, "habilidad");
  await vi.waitFor(() => expect(rows(target).map((r) => r.dataset.path)).toEqual([bundledSkill.path]));
  expect(groupButton(target, title).textContent).toContain("1");
});

it("opens the folded groups of the chosen agent, which can be folded again, and goes back to how they were", async () => {
  const bundled = { kind: "skill", scope: "bundled", name: "memory", description: "", path: "/b/memory/SKILL.md", readers: [{ agent: "agy", folder: "~/b" }] };
  mocks.invoke.mockImplementationOnce(async () => [...files, bundled]);
  const { target } = show();
  await vi.waitFor(() => expect(rows(target)).toHaveLength(files.length));
  const head = () => groupButton(target, "Incluidas con los agentes");

  agentFilter(target, "agy").click();
  flushSync();
  expect(rowOf(target, bundled.path)).not.toBeNull();
  head().click();
  flushSync();
  expect(rowOf(target, bundled.path)).toBeNull();
  agentFilter(target, "agy").click();
  flushSync();
  expect(head().getAttribute("aria-expanded")).toBe("false");
  expect(rows(target)).toHaveLength(files.length);
});

it.each([
  ["only one agent is left, which has no buttons", files.slice(4)],
  ["the list is empty", []],
])("drops the agent filter when %s", async (_, list) => {
  const { target } = await showReady();
  agentFilter(target, "codex").click();
  flushSync();
  mocks.invoke.mockImplementationOnce(async () => list);
  window.dispatchEvent(new Event("focus"));
  await vi.waitFor(() => expect(rows(target)).toHaveLength(list.length));
  expect(agentFilter(target, "codex")).toBeNull();

  window.dispatchEvent(new Event("focus"));
  await vi.waitFor(() => expect(rows(target)).toHaveLength(files.length));
  expect(agentFilter(target, "codex").getAttribute("aria-pressed")).toBe("false");
});

it("shows a file without readers and no agent icons", async () => {
  const sinLectores = {
    kind: "skill",
    scope: "space",
    name: "suelta",
    description: "Sin lectores",
    path: "/r/.agents/skills/suelta/SKILL.md",
  };
  mocks.invoke.mockImplementationOnce(async () => [sinLectores, files[1]]);
  const { target } = show();
  await vi.waitFor(() => expect(rowOf(target, sinLectores.path)).not.toBeNull());
  const row = rowOf(target, sinLectores.path);
  expect(row.querySelectorAll("img[data-agent]")).toHaveLength(0);
  expect(rowOf(target, files[1].path).querySelectorAll("img[data-agent]")).toHaveLength(2);
});
