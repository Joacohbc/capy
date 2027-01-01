import { describe, expect, it } from "vitest";
import { newTabIntent } from "@/layout/newTabIntent.js";

const click = (extra = {}) => ({ type: "mousedown", ctrlKey: false, metaKey: false, ...extra });

describe("newTabIntent", () => {
  it("records a Ctrl click for the next opening only", () => {
    let now = 0;
    const intent = newTabIntent(() => now);
    intent.record(click({ ctrlKey: true }));
    expect(intent.take()).toBe(true);
    expect(intent.take()).toBe(false);
  });

  it("forgets a Ctrl click after 1501 ms", () => {
    let now = 0;
    const intent = newTabIntent(() => now);
    intent.record(click({ ctrlKey: true }));
    now = 1501;
    expect(intent.take()).toBe(false);
  });

  it("does not record a key other than Enter", () => {
    const intent = newTabIntent(() => 0);
    intent.record({ type: "keydown", key: "a", ctrlKey: true });
    expect(intent.take()).toBe(false);
  });

  it("forgets a recorded click when dropped", () => {
    const intent = newTabIntent(() => 0);
    intent.record(click({ ctrlKey: true }));
    intent.drop();
    expect(intent.take()).toBe(false);
  });
});
