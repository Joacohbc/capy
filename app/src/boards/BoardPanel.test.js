// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke, isWebMode: () => false, isTauriRuntime: () => true, listen: async () => () => {} }));
vi.mock("@/viewers/MarkdownViewer.svelte", async () => import("@/questions/FakeAnswerEditor.test.svelte"));
// happy-dom runs the scripts of a parsed document in this window; `document.test.js` covers it.
vi.mock("@/boards/document.js", () => ({ boardDocument: (html) => html, fontCss: async () => "", themeCss: () => "" }));

import { featuresFromHello, setFeatures } from "@/lib/platform.js";
import BoardPanel from "@/boards/BoardPanel.svelte";
import { boards, noticeOf } from "@/boards/boards.js";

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
  setFeatures(featuresFromHello({ features: { agentPanels: true } }));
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
  await vi.waitFor(() => expect(calls("board_open")).toEqual([{ panel, document: "<p>live</p>" }]));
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
  await vi.waitFor(() => expect(target.textContent).toContain("Este tablero es de antes de abrir capy"));
  await Promise.resolve();
  expect(calls("board_open")).toEqual([]);
  target.querySelector("button").click();
  await vi.waitFor(() => expect(calls("board_open")).toHaveLength(1));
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
  boards.receive({ panel, kind: "ready" });
  flushSync();
  expect([...target.querySelectorAll("button")].map((b) => b.textContent)).toEqual(["Esperar", "Detener"]);
  vi.restoreAllMocks();
});

it("explains why a board is not in use, and only then", () => {
  for (const status of ["off", "loading", "live"]) expect(noticeOf(status, ""), status).toBeNull();
  expect(noticeOf("ended", "flood").text).toMatch(/demasiados mensajes/);
  expect(noticeOf("ended", "x").text).toBe("El tablero se detuvo: x");
  expect([noticeOf("asks").action, noticeOf("full").action]).toEqual(["Cargar", "Cargar"]);
});
