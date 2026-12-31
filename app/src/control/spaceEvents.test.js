import { describe, expect, it } from "vitest";
import { eventAuthor, eventText, unseenCount } from "@/control/spaceEvents.js";

describe("what happened in a Space", () => {
  it("names who did it and who it is for", () => {
    expect(eventAuthor({ by: "codex" })).toBe("codex");
    expect(eventAuthor({ by: null })).toBe("Tú");
    expect(eventAuthor({ by: "someone" })).toBe("Una terminal");
    expect(eventAuthor({ by: "codex", to: [{ agent: "agy", terminal: 1 }, { agent: "agy", terminal: 2 }, { agent: "claude", terminal: 3 }] })).toBe("codex → agy, claude");
  });

  it("says each kind in words", () => {
    expect(eventText({ kind: "topic", what: "api" })).toBe("guardó «api»");
    expect(eventText({ kind: "task", what: "T1 Probar", state: "doing" })).toBe("tarea T1 Probar · en curso");
    expect(eventText({ kind: "message", what: "hola" })).toBe("hola");
    expect(eventText({ kind: "other", what: "Revert x" })).toBe("Revert x");
  });

  it("counts what is newer than the last one seen", () => {
    const events = [{ id: "c" }, { id: "b" }, { id: "a" }];
    expect([unseenCount(events, "c"), unseenCount(events, "a"), unseenCount(events, null), unseenCount([], null)]).toEqual([0, 2, 3, 0]);
  });
});
