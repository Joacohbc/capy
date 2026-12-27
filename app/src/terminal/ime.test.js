import { describe, expect, it } from "vitest";
import { LiveInput, PAD } from "@/terminal/ime.js";

/** Feeds successive textarea contents and returns what the shell line ends up holding. */
function shell(...values) {
  const live = new LiveInput();
  let line = [];
  for (const value of values) {
    const { erase, insert } = live.sync(PAD + value);
    line = line.slice(0, line.length - erase).concat(Array.from(insert));
  }
  return line.join("");
}

describe("LiveInput", () => {
  it("sends each letter of a composed word as it is typed", () => {
    const live = new LiveInput();
    expect(live.sync(`${PAD}l`)).toEqual({ erase: 0, insert: "l" });
    expect(live.sync(`${PAD}ls`)).toEqual({ erase: 0, insert: "s" });
  });

  it("sends nothing again when the composition ends", () => {
    const live = new LiveInput();
    live.sync(`${PAD}hola`);
    expect(live.sync(`${PAD}hola`)).toEqual({ erase: 0, insert: "" });
  });

  it("replaces only what a suggestion or autocorrection changed", () => {
    const live = new LiveInput();
    live.sync(`${PAD}git stauts`);
    expect(live.sync(`${PAD}git status `)).toEqual({ erase: 3, insert: "tus " });
    expect(shell("teh", "the ", "the end")).toBe("the end");
  });

  it("erases, also with nothing typed", () => {
    const live = new LiveInput();
    live.sync(`${PAD}ab`);
    expect(live.sync(`${PAD}a`)).toEqual({ erase: 1, insert: "" });
    live.reset();
    expect(live.sync(PAD.slice(1))).toEqual({ erase: 1, insert: "" });
  });

  it("never erases real text when the caret is inside the padding", () => {
    const live = new LiveInput();
    expect(live.sync(`${PAD.slice(0, 10)}a${PAD.slice(10)}`)).toEqual({ erase: 0, insert: "a" });
    live.reset();
    live.sync(`${PAD}hola`);
    expect(live.sync(`${PAD.slice(0, 10)}x${PAD.slice(10)}hola`)).toEqual({ erase: 4, insert: "xhola" });
  });

  it("survives a select all: typing over it, or deleting it", () => {
    const live = new LiveInput();
    expect(live.sync("a")).toEqual({ erase: 0, insert: "a" });
    live.reset();
    live.sync(`${PAD}hola`);
    expect(live.sync("")).toEqual({ erase: 4, insert: "" });
    live.reset();
    expect(live.sync("")).toEqual({ erase: 1, insert: "" });
  });

  it("counts accents and emoji as one character", () => {
    const live = new LiveInput();
    live.sync(`${PAD}a`);
    expect(live.sync(`${PAD}a\u0301`)).toEqual({ erase: 1, insert: "a\u0301" });
    live.sync(`${PAD}👍🏽`);
    expect(live.sync(PAD)).toEqual({ erase: 1, insert: "" });
  });

  it("undoes the smart punctuation of iOS", () => {
    expect(shell("ls -", "ls --", "ls —", "ls —a")).toBe("ls --a");
    expect(shell("echo “hi”")).toBe('echo "hi"');
  });

  it("asks to start over when the padding runs out or the text grows too long", () => {
    const live = new LiveInput();
    expect(live.stale).toBe(false);
    live.sync(PAD.slice(20));
    expect(live.stale).toBe(true);
    expect(live.reset()).toBe(PAD);
    expect(live.stale).toBe(false);
    live.sync(PAD + "x".repeat(2000));
    expect(live.stale).toBe(true);
  });
});
