// @vitest-environment happy-dom
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import bridge from "@/boards/bridge.js?raw";

const sent = [];
let now = 0;
const send = (detail) => document.dispatchEvent(new CustomEvent("capy", { detail }));

// Each load of a board has its own document and its own bridge.
let listeners = [];
beforeAll(() => (window.webkit = { messageHandlers: { capy: { postMessage: (text) => sent.push(text) } } }));
beforeEach(() => {
  sent.length = now = 0;
  vi.spyOn(performance, "now").mockImplementation(() => now + 5000);
  const add = document.addEventListener.bind(document);
  vi.spyOn(document, "addEventListener").mockImplementation((name, hear) => (listeners.push([name, hear]), add(name, hear)));
  (0, eval)(bridge);
});
afterEach(() => {
  vi.restoreAllMocks();
  for (const [name, hear] of listeners) document.removeEventListener(name, hear);
  listeners = [];
});

it("lets through texts only, so nothing of the board is read in capy's process", () => {
  for (const detail of [null, 7, { toString: () => "x" }, ["x"], new String("x")]) send(detail);
  send("hello");
  expect(sent).toEqual(["hello"]);
});

it("ends a board that sends a long text, once", () => {
  send("x".repeat(8 * 1024));
  send("x".repeat(8 * 1024 + 1));
  send("more");
  expect(sent.map((text) => text.length)).toEqual([8 * 1024, "flood".length]);
});

it("ends a board that sends too many, not one that sends them slowly", () => {
  for (let i = 0; i < 600; i++) {
    now = i * 10;
    send("slow");
  }
  expect(sent).toHaveLength(600);
  now += 2000;
  for (let i = 0; i < 1000; i++) send("fast");
  expect([sent.length, sent.at(-1)]).toEqual([801, "flood"]);
});
