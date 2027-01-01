// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import BoardFrame from "@/boards/BoardFrame.svelte";
import { createInbox, createTouchWatch, framedDocument } from "@/boards/frame.js";

window.happyDOM.settings.disableJavaScriptEvaluation = true;
window.happyDOM.settings.disableIframePageLoading = true;

describe("what a board in a browser may say", () => {
  let at;
  let hear;
  let receive;
  let isTouched;
  beforeEach(() => {
    at = 0;
    isTouched = true;
    hear = { onOpen: vi.fn(), onError: vi.fn(), onFlood: vi.fn() };
    receive = createInbox({ ...hear, isTouched: () => isTouched, now: () => at });
  });
  const open = (file) => receive(JSON.stringify({ type: "open", ...file }));

  it("opens one file each second", () => {
    open({ path: "a.js", line: 3, end: 5, extra: "x" });
    open({ path: "b.js" });
    at = 1000;
    open({ path: "c.js" });
    expect(hear.onOpen.mock.calls).toEqual([[{ path: "a.js", line: 3, end: 5 }], [{ path: "c.js", line: undefined, end: undefined }]]);
  });

  it("takes nothing that is not one of its messages", () => {
    for (const data of [null, 7, { type: "open", path: "a" }, "{", "null", "[]", '{"type":"open"}', '{"type":"open","path":7}', '{"type":"open","path":"a","line":"1"}', '{"type":"open","path":"a","line":0}', '{"type":"error","text":{}}', '{"type":"run"}', JSON.stringify({ type: "open", path: "x".repeat(4097) })]) receive(data);
    for (const heard of Object.values(hear)) expect(heard).not.toHaveBeenCalled();
  });

  it("opens nothing by itself, nor a path with characters that are not seen", () => {
    isTouched = false;
    open({ path: "a.js" });
    isTouched = true;
    for (const hidden of ["\u202e", "\u034f", "\u2800", "\u3164", "\ufe00", "\u{e0041}"]) open({ path: `a${hidden}.js` });
    expect(hear.onOpen).not.toHaveBeenCalled();
    open({ path: "a.js" });
    expect(hear.onOpen).toHaveBeenCalledTimes(1);
    receive(JSON.stringify({ type: "error", text: "a\u202e\nb" }));
    expect(hear.onError).toHaveBeenCalledWith("a  b");
  });

  it("cuts a long error", () => {
    receive(JSON.stringify({ type: "error", text: "x".repeat(900) }));
    expect(hear.onError.mock.calls[0][0]).toHaveLength(500);
  });

  it("ends one that sends too many or too long, once, and not one that is slow", () => {
    for (let i = 0; i < 600; i++) (at = i * 10), receive({});
    expect(hear.onFlood).not.toHaveBeenCalled();
    at = 10_000;
    for (let i = 0; i < 300; i++) receive({});
    open({ path: "a.js" });
    expect(hear.onFlood).toHaveBeenCalledTimes(1);
    expect(hear.onOpen).not.toHaveBeenCalled();
    createInbox({ ...hear, now: () => 0 })("x".repeat(8 * 1024 + 1));
    expect(hear.onFlood).toHaveBeenCalledTimes(2);
    createInbox({ ...hear, now: () => 0 })("€".repeat(3000));
    expect(hear.onFlood).toHaveBeenCalledTimes(3);
  });
});

it("counts a touch on a phone, where no pointer enters, once the last one elsewhere is old", () => {
  let at = 0;
  const frame = {};
  const touch = createTouchWatch(() => at);
  Object.defineProperty(navigator, "userActivation", { value: { isActive: true }, configurable: true });
  Object.defineProperty(document, "activeElement", { value: frame, configurable: true });
  touch.elsewhere();
  at = 5000;
  const soon = touch.isTouched(frame);
  at = 5001;
  const later = touch.isTouched(frame);
  delete document.activeElement;
  delete navigator.userActivation;
  expect([soon, later, touch.isTouched(null)]).toEqual([false, true, false]);
});

describe("a board in a browser", () => {
  let shown;
  let props;
  const show = () => {
    const target = document.body.appendChild(document.createElement("div"));
    props = { title: "Flow", read: vi.fn(async () => "<p>live</p>"), onOpen: vi.fn(), onFocusRequest: vi.fn() };
    shown = mount(BoardFrame, { target, props });
    flushSync();
    return target;
  };
  const say = (source, data) => {
    const event = new MessageEvent("message", { data });
    Object.defineProperty(event, "source", { value: source });
    window.dispatchEvent(event);
    flushSync();
  };
  const running = async (target) => {
    target.querySelector("button").click();
    return vi.waitFor(() => {
      flushSync();
      const frame = target.querySelector("iframe");
      expect(frame).toBeTruthy();
      return frame;
    });
  };
  afterEach(() => {
    unmount(shown);
    document.body.replaceChildren();
  });

  it("runs nothing before a click, and then without the origin of capy", async () => {
    const target = show();
    expect(target.querySelector("iframe")).toBe(null);
    expect(props.read).not.toHaveBeenCalled();
    const frame = await running(target);
    expect(frame.getAttribute("sandbox")).toBe("allow-scripts");
    expect(frame.hasAttribute("src")).toBe(false);
    expect(frame.getAttribute("srcdoc")).toMatch(/^<!doctype html>.*<meta http-equiv="Content-Security-Policy"/s);
  });

  it("hears only its own frame", async () => {
    const target = show();
    const frame = await running(target);
    const file = JSON.stringify({ type: "open", path: "a.js" });
    say(window, file);
    expect(props.onOpen).not.toHaveBeenCalled();
    say(frame.contentWindow, file);
    expect(props.onOpen, "nobody touched it").not.toHaveBeenCalled();
    Object.defineProperty(navigator, "userActivation", { value: { isActive: true }, configurable: true });
    say(frame.contentWindow, file);
    expect(props.onOpen, "the user touched another part of capy").not.toHaveBeenCalled();
    Object.defineProperty(document, "activeElement", { value: frame, configurable: true });
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "a" }));
    say(frame.contentWindow, file);
    expect(props.onOpen, "the board took the keyboard while the user typed").not.toHaveBeenCalled();
    await new Promise((resolve) => setTimeout(resolve, 5));
    frame.dispatchEvent(new PointerEvent("pointerenter"));
    say(frame.contentWindow, file);
    delete document.activeElement;
    delete navigator.userActivation;
    expect(props.onOpen).toHaveBeenCalledTimes(1);
  });

  it("tells the first error of its code, and goes away when it sends too much", async () => {
    const target = show();
    const frame = await running(target);
    for (const text of ["first <b>", "second"]) say(frame.contentWindow, JSON.stringify({ type: "error", text }));
    expect(target.querySelector(".error").textContent).toContain("first <b>");
    const source = frame.contentWindow;
    for (let i = 0; i < 300; i++) say(source, "{}");
    expect(target.querySelector("iframe")).toBe(null);
    expect(target.querySelector("[role=alert]").textContent).toBeTruthy();
    expect(target.querySelector("button")).toBeTruthy();
  });

  it("says why it cannot be read, and lets try again", async () => {
    const target = show();
    props.read.mockRejectedValueOnce("gone");
    target.querySelector("button").click();
    await vi.waitFor(() => expect((flushSync(), target.textContent)).toContain("gone"));
    await running(target);
  });
});

it("puts the bridge before the code of the agent, and the policy before all", async () => {
  const text = await framedDocument("<script>mine()</script>", { title: "x" });
  const order = ["Content-Security-Policy", "RTCPeerConnection", "window.capy =", "mine()"].map((part) => text.indexOf(part));
  expect(order.every((at, i) => at > (order[i - 1] ?? 0))).toBe(true);
  expect(text.lastIndexOf("RTCPeerConnection", order[3])).toBeGreaterThan(0);
});
