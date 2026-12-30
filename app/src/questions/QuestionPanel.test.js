// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke, isWebMode: () => false, isTauriRuntime: () => true, listen: async () => () => {} }));
vi.mock("@/viewers/MarkdownViewer.svelte", async () => import("@/questions/FakeAnswerEditor.test.svelte"));
vi.mock("@/questions/AnswerEditor.svelte", async () => import("@/questions/FakeAnswerEditor.test.svelte"));

import { featuresFromHello, setFeatures } from "@/lib/platform.js";
import QuestionPanel from "@/questions/QuestionPanel.svelte";

const DESKTOP = featuresFromHello({ features: { agentPanels: true } });
const asked = { id: "q1", context: null, agent: "claude", started: 5, terminal: 7, question: "Which one?", options: ["Postgres", "SQLite"] };
let shown;

function show(state = {}, props = {}) {
  const target = document.body.appendChild(document.createElement("div"));
  const onState = vi.fn();
  const component = mount(QuestionPanel, { target, props: { state: { ...asked, ...state }, agent: { agent: "claude", state: "done" }, isKnown: true, onState, ...props } });
  flushSync();
  shown = component;
  return { target, onState, button: (text) => [...target.querySelectorAll("button")].find((b) => b.textContent === text) };
}
const settle = () => vi.waitFor(() => expect(mocks.invoke).toHaveBeenCalled());

beforeEach(() => {
  setFeatures(DESKTOP);
  mocks.invoke.mockReset().mockResolvedValue(true);
});
afterEach(() => unmount(shown));

it("sends the answer once, with Enter, to the terminal that asked", async () => {
  const { button, onState } = show({ option: 1 });
  button("Enviar respuesta").click();
  button("Enviar respuesta").click();
  await vi.waitFor(() => expect(onState).toHaveBeenCalledWith({ answered: "sent" }));
  expect(mocks.invoke.mock.calls).toEqual([["question_answer", { asker: { id: "q1", terminal: 7, started: 5, agent: "claude" }, text: expect.stringContaining("SQLite"), enter: true, again: false }]]);
});

it("leaves Enter to the user when this window cannot know that the agent stayed", async () => {
  const { target, button, onState } = show({ option: 0 }, { isKnown: false });
  expect(target.textContent).toContain("sin pulsar Enter");
  button("Enviar respuesta").click();
  await vi.waitFor(() => expect(onState).toHaveBeenCalledWith({ answered: "typed" }));
  expect(mocks.invoke.mock.calls[0][1].enter).toBe(false);
});

it("does not send while the agent works or shows a prompt", () => {
  for (const state of ["working", "waiting"]) {
    const { button } = show({ option: 0 }, { agent: { agent: "claude", state } });
    expect(button("Enviar respuesta").disabled).toBe(true);
  }
});

it("says that another window answered, and can send again", async () => {
  mocks.invoke.mockResolvedValueOnce(false);
  const { target, button, onState } = show({ option: 0 });
  button("Enviar respuesta").click();
  await vi.waitFor(() => expect(target.textContent).toContain("Ya se respondió"));
  expect(onState).not.toHaveBeenCalled();
  button("Volver a enviar").click();
  await vi.waitFor(() => expect(onState).toHaveBeenCalledWith({ answered: "sent" }));
  expect(mocks.invoke.mock.calls[1][1].again).toBe(true);
});

it("shows why the answer did not arrive, and it can be sent later", async () => {
  mocks.invoke.mockRejectedValueOnce("claude todavía no terminó su turno");
  const { target, button, onState } = show({ option: 0 });
  button("Enviar respuesta").click();
  await vi.waitFor(() => expect(target.textContent).toContain("todavía no terminó"));
  expect(onState).not.toHaveBeenCalled();
  expect(button("Enviar respuesta").disabled).toBe(false);
});

it("takes an option back with a second click", () => {
  const { target, onState } = show({ option: 0 });
  const [first, second] = target.querySelectorAll("input");
  first.click();
  second.click();
  expect(onState.mock.calls).toEqual([[{ option: null }], [{ option: 1 }]]);
});

it("says that the context is gone", async () => {
  mocks.invoke.mockRejectedValue("no existe");
  const { target } = show({ context: "/state/q1.md" });
  await settle();
  await vi.waitFor(() => expect(target.textContent).toContain("ya no está"));
  expect(target.textContent).toContain("Which one?");
});

it("offers nothing where the agent's terminal is not on this machine", () => {
  setFeatures(featuresFromHello({ features: {} }));
  const { target } = show({ option: 0, context: "/state/q1.md" });
  expect(target.textContent).toContain("capy de escritorio");
  expect(target.querySelector("button, input")).toBeNull();
  expect(mocks.invoke).not.toHaveBeenCalled();
});
