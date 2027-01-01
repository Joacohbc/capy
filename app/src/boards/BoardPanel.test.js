// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke, isWebMode: () => false, isTauriRuntime: () => true, listen: async (_, hear) => void (mocks.hear = hear) }));
vi.mock("@/viewers/MarkdownViewer.svelte", async () => import("@/questions/FakeAnswerEditor.test.svelte"));
// happy-dom runs the scripts of a parsed document in this window; `document.test.js` covers it.
vi.mock("@/boards/document.js", () => ({ boardDocument: (html) => html, fontFaces: () => [], fontFamilies: () => [], themeCss: () => "" }));

import { featuresFromHello, setFeatures } from "@/lib/platform.js";
import BoardPanel from "@/boards/BoardPanel.svelte";
import { boards, forgetClick, hearBoards, noticeOf } from "@/boards/boards.js";

let shown;
let count = 0;
function show(state = {}, props = {}) {
  const target = document.body.appendChild(document.createElement("div"));
  const id = `b${++count}`;
  if (props.isNew !== false) boards.allow(id);
  shown = mount(BoardPanel, { target, props: { panelId: `p${count}`, state: { id, title: "Flow", terminal: 7, text: null, html: "/s/b.html", ...state }, ...props } });
  flushSync();
  return { target, panel: `p${count}` };
}
const calls = (name) => mocks.invoke.mock.calls.filter(([command]) => command === name).map(([, args]) => args);

beforeEach(() => {
  setFeatures(featuresFromHello({ features: { agentPanels: true, window: true } }));
  mocks.invoke.mockReset().mockImplementation(async (command) => (command === "file_read" ? { text: "<p>live</p>" } : null));
});
afterEach(() => {
  if (shown) unmount(shown);
  shown = null;
  boards.keep(new Set());
  document.body.replaceChildren();
});

it("loads the live part in its own view", async () => {
  const { panel } = show();
  await vi.waitFor(() => expect(calls("board_open")).toEqual([{ panel, load: expect.any(Number), document: "<p>live</p>", fonts: [] }]));
});

it("is seen in its place without anything having to move", async () => {
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({ left: 1, top: 2, width: 30, height: 40, right: 31, bottom: 42 });
  const { panel } = show();
  await vi.waitFor(() => expect(calls("board_open")).toHaveLength(1));
  boards.receive({ panel, load: calls("board_open")[0].load, kind: "ready" });
  expect(calls("board_place").at(-1)).toEqual({ panel, rect: { x: 1, y: 2, width: 30, height: 40 }, zoom: 1, turn: expect.any(Number) });
  vi.restoreAllMocks();
});

it("does not start once its panel left the screen", async () => {
  let give;
  mocks.invoke.mockImplementation((command) => (command === "file_read" ? new Promise((resolve) => (give = resolve)) : Promise.resolve(null)));
  show();
  unmount(shown);
  shown = null;
  mocks.invoke.mockImplementation(async (command) => (command === "file_read" ? { text: "<p>live</p>" } : null));
  give({ text: "<p>live</p>" });
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(calls("board_open")).toEqual([]);
});

it("leaves the keyboard in the view after a click there, and takes it otherwise", async () => {
  const { target, panel } = show();
  await vi.waitFor(() => expect(calls("board_open")).toHaveLength(1));
  const onFocus = vi.fn();
  await hearBoards({ onFocus });
  mocks.hear({ payload: { panel, load: calls("board_open")[0].load, kind: "focused" } });
  expect(onFocus).toHaveBeenCalledWith(panel);
  unmount(shown);
  const at = (focused) => {
    target.replaceChildren();
    shown = mount(BoardPanel, { target, props: { panelId: panel, state: { id: "x", title: "Flow", text: null, html: "/s/b.html" }, focused } });
    flushSync();
    const hasIt = target.querySelector(".board") === document.activeElement;
    unmount(shown);
    shown = null;
    return hasIt;
  };
  expect(at(true), "the click").toBe(false);
  expect(at(false)).toBe(false);
  expect(at(true), "later, by keyboard").toBe(true);
  forgetClick(panel);
});

it("takes the keyboard when the view gives it back, unless a dialog has it", async () => {
  const { target, panel } = show({}, { focused: true });
  await hearBoards({ onFocus: () => document.activeElement.blur() });
  await vi.waitFor(() => expect(calls("board_open")).toHaveLength(1));
  const say = (kind) => mocks.hear({ payload: { panel, load: calls("board_open")[0].load, kind } });
  const root = target.querySelector(".board");
  say("focused");
  expect(document.activeElement).toBe(document.body);
  say("released");
  expect(document.activeElement).toBe(root);
  say("focused");
  const dialog = document.body.appendChild(document.createElement("input"));
  dialog.focus();
  say("released");
  expect(document.activeElement).toBe(dialog);
});

it("runs nothing without the desktop, nor in a Space of another machine", async () => {
  for (const [features, isLocal] of [[{}, true], [{ agentPanels: true }, false]]) {
    setFeatures(featuresFromHello({ features }));
    const { target } = show({ text: "/etc/passwd" }, { isLocal });
    await Promise.resolve();
    expect(target.textContent).toContain("Ábrelo en capy de escritorio");
    expect(mocks.invoke).not.toHaveBeenCalled();
    unmount(shown);
    shown = null;
  }
});

it("asks for a click after capy started again", async () => {
  const { target } = show({}, { isNew: false });
  await vi.waitFor(() => expect(target.textContent).toContain("Este tablero no está cargado"));
  await Promise.resolve();
  expect(calls("board_open")).toEqual([]);
  target.querySelector("button").click();
  await vi.waitFor(() => expect(calls("board_open")).toHaveLength(1));
});

it("says that its files are gone when they leave before the click", async () => {
  const { target } = show({}, { isNew: false });
  await vi.waitFor(() => expect(target.querySelector("button")).not.toBeNull());
  mocks.invoke.mockImplementation((command) => (command === "file_read" ? Promise.reject({ kind: "too_large", size: 1 }) : Promise.resolve(null)));
  target.querySelector("button").click();
  await vi.waitFor(() => expect(target.textContent).toContain("El tablero se detuvo: No se pudo leer el tablero"));
  mocks.invoke.mockImplementation((command) => (command === "file_read" ? Promise.reject({ kind: "not_found" }) : Promise.resolve(null)));
  target.querySelector("button").click();
  await vi.waitFor(() => expect(target.textContent).toContain("El contenido de este tablero ya no está"));
});

it("says once that its files are gone, or which part is", async () => {
  mocks.invoke.mockRejectedValue(new Error("no existe"));
  const { target } = show({ text: "/s/b.md" });
  await vi.waitFor(() => expect(target.querySelector(".gap").textContent).toMatch(/ya no está/));
  expect(target.querySelector(".text")).toBeNull();
  expect(calls("board_open")).toEqual([]);
  unmount(shown);
  mocks.invoke.mockImplementation(async (command, { path } = {}) => {
    if (path?.endsWith(".md")) throw new Error("no existe");
    return command === "file_read" ? { text: "<p>live</p>" } : null;
  });
  const half = show({ text: "/s/b.md" });
  await vi.waitFor(() => expect(half.target.querySelector(".text").textContent).toMatch(/ya no está/));
  await vi.waitFor(() => expect(calls("board_open")).toHaveLength(1));
});

it("offers to wait or to stop when it does not answer", async () => {
  const { target, panel } = show();
  await vi.waitFor(() => expect(calls("board_open")).toHaveLength(1));
  vi.spyOn(boards, "statusOf").mockReturnValue("stuck");
  boards.receive({ panel, load: calls("board_open")[0].load, kind: "ready" });
  flushSync();
  expect([...target.querySelectorAll("button")].map((b) => b.textContent)).toEqual(["Esperar", "Detener"]);
  vi.restoreAllMocks();
});

it("explains why a board is not in use, and only then", () => {
  for (const status of ["off", "loading", "live"]) expect(noticeOf(status, ""), status).toBeNull();
  expect(noticeOf("ended", "flood").text).toMatch(/demasiados datos/);
  expect(noticeOf("ended", "x").text).toBe("El tablero se detuvo: x");
  expect([noticeOf("asks").action, noticeOf("full").action]).toEqual(["Cargar", "Cargar"]);
});

it("has no native view in a browser: its text, and a button for the live part", async () => {
  setFeatures(featuresFromHello({ features: { agentPanels: true } }));
  const { target } = show({ text: "/s/b.md" });
  await new Promise((resolve) => setTimeout(resolve, 20));
  flushSync();
  expect(target.querySelector(".text")).toBeTruthy();
  expect(target.querySelector(".live button")).toBeTruthy();
  expect(calls("board_open")).toEqual([]);
  expect(calls("board_place")).toEqual([]);
});
