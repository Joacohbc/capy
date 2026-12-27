import { describe, expect, it } from "vitest";
import { MODE_APP_CURSOR } from "@/terminal/frame.js";
import { encodeKey } from "@/terminal/keys.js";
import { armedKey, keyEvent, NO_MODIFIERS, TOUCH_KEYS, TouchScroll } from "@/terminal/touch.js";

const press = (id, armed, modes) => encodeKey(keyEvent(TOUCH_KEYS.find((k) => k.id === id), armed), modes);

describe("touch key bar", () => {
  it("encodes its keys like a real keyboard", () => {
    expect(press("esc")).toBe("\x1b");
    expect(press("interrupt")).toBe("\x03");
    expect(press("backtab")).toBe("\x1b[Z");
    expect(press("up")).toBe("\x1b[A");
    expect(press("up", undefined, MODE_APP_CURSOR)).toBe("\x1bOA");
  });

  it("applies the armed modifiers to keys and typed letters", () => {
    expect(press("left", { ctrl: true, alt: false })).toBe("\x1b[1;5D");
    expect(encodeKey(keyEvent({ key: "r" }, { ctrl: true, alt: false }))).toBe("\x12");
    expect(encodeKey(keyEvent({ key: "b" }, { ctrl: false, alt: true }))).toBe("\x1bb");
  });
});

describe("armedKey", () => {
  const ctrl = { ctrl: true, alt: false };
  const alt = { ctrl: false, alt: true };

  it("turns one typed character or Enter into a chord", () => {
    expect(encodeKey(armedKey("c", ctrl))).toBe("\x03");
    expect(encodeKey(armedKey("\n", ctrl))).toBe("\r");
    expect(encodeKey(armedKey("\n", alt))).toBe("\x1b\r");
  });

  it("never swallows a longer text, which must reach the paste confirmation", () => {
    expect(armedKey("rm a\nrm b\n", ctrl)).toBeNull();
    expect(armedKey("", ctrl)).toBeNull();
    expect(armedKey("c", NO_MODIFIERS)).toBeNull();
  });
});

describe("TouchScroll", () => {
  it("ignores a tap and scrolls with the finger past the threshold", () => {
    const touch = new TouchScroll();
    touch.start(1, 100);
    expect(touch.move(1, 97)).toBe(0);
    expect(touch.move(1, 80)).toBe(20);
    expect(touch.move(1, 85)).toBe(-5);
  });

  it("stops with a second finger", () => {
    const touch = new TouchScroll();
    touch.start(1, 100);
    touch.start(2, 50);
    expect(touch.move(1, 40)).toBe(0);
  });
});
