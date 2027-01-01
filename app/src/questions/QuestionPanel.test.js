// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke, isWebMode: () => false, isTauriRuntime: () => true, listen: async () => () => {} }));
vi.mock("@/viewers/MarkdownViewer.svelte", async () => import("@/questions/FakeAnswerEditor.test.svelte"));
vi.mock("@/questions/AnswerEditor.svelte", async () => import("@/questions/FakeAnswerEditor.test.svelte"));

import { featuresFromHello, setFeatures } from "@/lib/platform.js";
import QuestionHost from "@/questions/QuestionHost.test.svelte";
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
  return { target, onState, button: (text) => [...target.querySelectorAll("button")].find((b) => b.textContent.startsWith(text)) };
}
const settle = () => vi.waitFor(() => expect(mocks.invoke).toHaveBeenCalled());

beforeEach(() => {
  setFeatures(DESKTOP);
  mocks.invoke.mockReset().mockResolvedValue("sent");
});
afterEach(() => {
  unmount(shown);
  document.body.replaceChildren();
});

it("sends the answer once, with Enter, to the terminal that asked", async () => {
  const { button, onState } = show({ option: 1 });
  button("Enviar respuesta").click();
  button("Enviar respuesta").click();
  await vi.waitFor(() => expect(onState).toHaveBeenCalledWith(expect.objectContaining({ answered: "sent" }), "q1"));
  expect(mocks.invoke.mock.calls).toEqual([["question_answer", { asker: { id: "q1", terminal: 7, started: 5, agent: "claude" }, text: expect.stringContaining("SQLite"), enter: true, again: false }]]);
});

it("leaves Enter to the user when this window cannot know that the agent stayed", async () => {
  mocks.invoke.mockResolvedValueOnce("typed");
  const { target, button, onState } = show({ option: 0 }, { isKnown: false });
  expect(target.textContent).toContain("sin pulsar Enter");
  button("Enviar respuesta").click();
  await vi.waitFor(() => expect(onState).toHaveBeenCalledWith(expect.objectContaining({ answered: "typed" }), "q1"));
  expect(mocks.invoke.mock.calls[0][1].enter).toBe(false);
});

it("does not send while the agent works or shows a prompt", () => {
  for (const state of ["working", "waiting"]) {
    const { button } = show({ option: 0 }, { agent: { agent: "claude", state } });
    expect(button("Enviar respuesta").disabled).toBe(true);
  }
});

it("ends its wait when another window answered, and can send again", async () => {
  mocks.invoke.mockResolvedValueOnce("taken");
  const first = show({ option: 0 });
  first.button("Enviar respuesta").click();
  await vi.waitFor(() => expect(first.onState).toHaveBeenCalledWith({ answered: "taken" }, "q1"));
  unmount(shown);
  const { target, button, onState } = show({ option: 0, answered: "taken" });
  expect(target.textContent).toContain("Ya se respondió");
  expect(show({ option: 0, answered: "taken" }, { agent: { agent: "claude", state: "working" } }).target.textContent).toMatch(/Ya se respondió · .*turno/);
  button("Volver a enviar").click();
  await vi.waitFor(() => expect(onState).toHaveBeenCalledWith(expect.objectContaining({ answered: "sent" }), "q1"));
  expect(mocks.invoke.mock.calls[1][1].again).toBe(true);
});

it("tells from the first key that the user is writing, before the editor gives the text", () => {
  for (const event of ["beforeinput", "paste", "drop"]) {
    const { target, onState } = show();
    const editor = target.querySelector(".write").appendChild(document.createElement("div"));
    // The editor keeps these events to itself.
    editor.addEventListener(event, (e) => e.stopPropagation());
    editor.dispatchEvent(new Event(event, { bubbles: true, cancelable: true }));
    expect(onState.mock.calls, event).toEqual([[{ isWriting: true }, "q1"]]);
  }
});

it("does not wait for a text that the editor refused", () => {
  vi.useFakeTimers();
  const { target, onState } = show({ isWriting: true, draft: "" });
  onState.mockClear();
  target.querySelector(".write").dispatchEvent(new Event("paste", { bubbles: true }));
  vi.advanceTimersByTime(2000);
  target.querySelector(".write").dispatchEvent(new Event("beforeinput", { bubbles: true }));
  vi.advanceTimersByTime(2000);
  expect(onState, "the wait starts again with each key").not.toHaveBeenCalled();
  vi.advanceTimersByTime(2000);
  expect(onState.mock.calls).toEqual([[{ isWriting: false }, "q1"]]);
  vi.useRealTimers();
});

it("does not leave the question waiting for a text when its panel closes", () => {
  vi.useFakeTimers();
  const { target, onState } = show({ isWriting: true, draft: "" });
  target.querySelector(".write").dispatchEvent(new Event("paste", { bubbles: true }));
  onState.mockClear();
  unmount(shown);
  shown = null;
  expect(onState, "the editor may still give its text").not.toHaveBeenCalled();
  vi.advanceTimersByTime(3000);
  expect(onState.mock.calls).toEqual([[{ isWriting: false }, "q1"]]);
  vi.useRealTimers();
});

it("shows the whole option that the arrow keys choose", () => {
  const { target } = show();
  const label = target.querySelectorAll(".options label")[1];
  const scroll = vi.spyOn(label, "scrollIntoView").mockImplementation(() => {});
  label.querySelector("input").click();
  expect(scroll).toHaveBeenCalledWith({ block: "nearest" });
});

it("starts again without the marks of a text that was not kept", () => {
  expect(show({ isWriting: true, draft: "a" }).onState).toHaveBeenCalledWith({ isWriting: false, isTooLong: false }, "q1");
});

it("sends with Ctrl+Enter from the editor, but not what cannot be sent", async () => {
  const press = (target) => target.querySelector(".write").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
  press(show().target);
  await Promise.resolve();
  expect(mocks.invoke).not.toHaveBeenCalled();
  unmount(shown);
  press(show({ option: 0 }).target);
  await settle();
});

it("does not send an answer that turned out to be empty", async () => {
  const { target, button } = show({ isWriting: true });
  button("Enviar respuesta").click();
  await vi.waitFor(() => expect(target.textContent).toContain("Elige una opción"));
  expect(mocks.invoke).not.toHaveBeenCalled();
});

it("writes after a click in the empty room of the editor", () => {
  const { target } = show();
  const line = target.querySelector(".write").appendChild(document.createElement("div"));
  line.setAttribute("contenteditable", "true");
  line.tabIndex = 0;
  target.querySelector(".write").click();
  expect(document.activeElement).toBe(line);
});

it("sends once however the gesture is repeated", async () => {
  const press = (target, repeat = false) => target.querySelector(".question").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, repeat, bubbles: true, cancelable: true }));
  for (const answered of ["sent", "typed", "taken"]) {
    press(show({ option: 0, answered }).target);
    unmount(shown);
  }
  press(show({ option: 0 }).target, true);
  unmount(shown);
  await Promise.resolve();
  expect(mocks.invoke).not.toHaveBeenCalled();
  mocks.invoke.mockResolvedValueOnce("taken");
  const { button, onState } = show({ option: 0 });
  button("Enviar respuesta").click();
  await vi.waitFor(() => expect(onState).toHaveBeenCalled());
  await new Promise((resolve) => setTimeout(resolve));
  flushSync();
  expect(button("Enviar respuesta").disabled, "the second click of a double one").toBe(true);
});

it("leaves the editor with Escape and Tab, and writes with Tab alone", () => {
  const { target } = show();
  const line = target.querySelector(".write").appendChild(document.createElement("div"));
  const reached = vi.fn();
  line.addEventListener("keydown", (e) => reached(e.key));
  for (const key of ["Tab", "Escape", "Shift", "Tab", "Escape", "a", "Tab"]) line.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  expect(reached.mock.calls.flat()).toEqual(["Tab", "Escape", "Shift", "Escape", "a", "Tab"]);
});

it("keeps a text over the limit while the window lives", async () => {
  const long = "a".repeat(20_001);
  const first = show();
  await vi.waitFor(() => expect(first.target.querySelector("[data-draft]")).not.toBeNull());
  first.target.querySelector("[data-draft]").dispatchEvent(new CustomEvent("draft", { detail: long }));
  expect(first.onState).toHaveBeenLastCalledWith({ isWriting: false, isTooLong: true }, "q1");
  unmount(shown);
  const again = show({ isTooLong: true, draft: "old" });
  await vi.waitFor(() => expect(again.target.querySelector("[data-draft]").dataset.draft).toBe(long));
  again.target.querySelector("[data-draft]").dispatchEvent(new CustomEvent("draft", { detail: "short" }));
  expect(again.onState).toHaveBeenLastCalledWith({ draft: "short", isWriting: false, isTooLong: false }, "q1");
});

it("takes the keyboard only when the panel has the focus", () => {
  const { target } = show({ option: 1 }, { focused: false });
  expect(target.contains(document.activeElement)).toBe(false);
  unmount(shown);
  const other = show({ option: 1 }, { focused: true }).target;
  expect(document.activeElement).toBe(other.querySelectorAll("input")[1]);
});

it("leaves the keyboard where the user types when the agent asks again", async () => {
  const box = document.body.appendChild(document.createElement("textarea"));
  box.focus();
  const { target } = show({ option: 1 }, { focused: true });
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(document.activeElement).toBe(box);
  expect(target.querySelectorAll("input")).toHaveLength(2);
  box.remove();
});

it("takes the keyboard from a terminal when the user comes back to the panel", () => {
  const terminal = document.body.appendChild(document.createElement("textarea"));
  terminal.focus();
  shown = mount(QuestionHost, { target: document.body, props: { question: asked } });
  flushSync();
  expect(document.activeElement).toBe(terminal);
  for (const value of [false, true]) {
    shown.setFocus(value);
    flushSync();
  }
  expect(document.activeElement).toBe(document.querySelector("input"));
});

it("records the answer that was sent, not what changed meanwhile", async () => {
  let deliver;
  mocks.invoke.mockReturnValueOnce(new Promise((resolve) => (deliver = resolve)));
  const { button, onState } = show({ option: 1, draft: "text" });
  button("Enviar respuesta").click();
  await settle();
  deliver("sent");
  await vi.waitFor(() => expect(onState).toHaveBeenCalledWith({ answered: "sent", option: 1, draft: "text" }, "q1"));
});

it("shows and sends the text that another window wrote", async () => {
  shown = mount(QuestionHost, { target: document.body, props: { question: asked } });
  const editor = () => document.querySelector("[data-draft]");
  await vi.waitFor(() => expect(editor()).not.toBeNull());
  const first = editor();
  first.dispatchEvent(new CustomEvent("draft", { detail: "mine" }));
  flushSync();
  expect(editor(), "its own text does not open it again").toBe(first);
  shown.patch({ draft: "from the other window" });
  flushSync();
  expect(editor().dataset.draft).toBe("from the other window");
  [...document.querySelectorAll("button")].find((b) => b.textContent.startsWith("Enviar respuesta")).click();
  await settle();
  expect(mocks.invoke.mock.calls[0][1].text).toContain("from the other window");
});

it("does not lose a text over the limit when another window wrote", async () => {
  shown = mount(QuestionHost, { target: document.body, props: { question: { ...asked, id: "long" } } });
  await vi.waitFor(() => expect(document.querySelector("[data-draft]")).not.toBeNull());
  const editor = document.querySelector("[data-draft]");
  editor.dispatchEvent(new CustomEvent("draft", { detail: "x".repeat(20_001) }));
  shown.patch({ draft: "other" });
  flushSync();
  expect(document.querySelector("[data-draft]")).toBe(editor);
});

it("does not open the editor again while the user writes in it", async () => {
  shown = mount(QuestionHost, { target: document.body, props: { question: asked } });
  await vi.waitFor(() => expect(document.querySelector("[data-draft]")).not.toBeNull());
  shown.patch({ isWriting: true, draft: "other" });
  flushSync();
  expect(document.querySelector("[data-draft]").dataset.draft).toBe("");
});

it("does nothing in a Space of another machine", () => {
  const { target } = show({ option: 0, context: "/etc/passwd" }, { isLocal: false });
  expect(target.querySelector("button, input")).toBeNull();
  expect(mocks.invoke).not.toHaveBeenCalled();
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
  expect(onState.mock.calls).toEqual([[{ option: null }, "q1"], [{ option: 1 }, "q1"]]);
  first.dispatchEvent(new KeyboardEvent("keydown", { key: " ", bubbles: true, cancelable: true }));
  expect(onState).toHaveBeenLastCalledWith({ option: null }, "q1");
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

it("sends Enter with the process that asked, even when this window did not see the agent", async () => {
  const process = { pid: 4321, started: 9876 };
  const { target, button, onState } = show({ option: 0, process }, { isKnown: false });
  expect(target.textContent).not.toContain("Se escribirá en su terminal sin pulsar Enter");
  button("Enviar respuesta").click();
  await vi.waitFor(() => expect(onState).toHaveBeenCalledWith(expect.objectContaining({ answered: "sent" }), "q1"));
  expect(mocks.invoke).toHaveBeenCalledWith("question_answer", expect.objectContaining({
    asker: expect.objectContaining({ id: "q1", terminal: 7, started: 5, agent: "claude", process }),
    enter: true,
  }));
});
