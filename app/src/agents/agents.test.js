import { describe, expect, it } from "vitest";
import { agentIconUrl, DEFAULT_AGENTS, mostUrgent, toSpecs, normalizeState, parseAgents, shouldNotify } from "@/agents/agents.js";

describe("agents config", () => {
  it("extends, overrides and disables defaults", () => {
    expect(parseAgents(null)).toEqual(DEFAULT_AGENTS);
    const agents = parseAgents({ agents: [{ name: "goose" }, { name: "claude", matches: ["claude", "cc"] }, { name: "aider", disabled: true }, { bogus: 1 }] });
    expect(agents.find((a) => a.name === "goose")).toEqual({ name: "goose", matches: ["goose"], prompts: [], icon: undefined });
    expect(agents.find((a) => a.name === "claude").matches).toEqual(["claude", "cc"]);
    expect(agents.some((a) => a.name === "aider")).toBe(false);
    expect(parseAgents([{ name: "x", prompts: ["> ", 3] }]).at(-1).prompts).toEqual(["> "]);
  });

  it("normalizes daemon states", () => {
    expect(normalizeState("Waiting")).toBe("waiting");
    expect(normalizeState(undefined)).toBe("idle");
  });
});

describe("notifications", () => {
  const base = { prev: "working", next: "waiting", visible: false, focused: true, lastAt: 0, now: 100_000 };

  it("fires when a hidden agent starts waiting, at most every 30 s", () => {
    expect(shouldNotify(base)).toBe(true);
    expect(shouldNotify({ ...base, visible: true, focused: false })).toBe(true);
    expect(shouldNotify({ ...base, visible: true })).toBe(false);
    expect(shouldNotify({ ...base, prev: "waiting" })).toBe(false);
    expect(shouldNotify({ ...base, next: "done" })).toBe(true);
    expect(shouldNotify({ ...base, next: "idle" })).toBe(false);
    expect(shouldNotify({ ...base, lastAt: 80_000 })).toBe(false);
  });

  it("picks the most urgent state", () => {
    expect(mostUrgent(["idle", "done", "working"])).toBe("working");
    expect(mostUrgent(["working", "waiting"])).toBe("waiting");
    expect(mostUrgent(["idle", null])).toBe(null);
  });

  it("resolves agent icons, keeps custom ones safe and leaves them out of the daemon specs", () => {
    const agents = parseAgents({ agents: [{ name: "goose", icon: "robots" }, { name: "evil", icon: "../x" }, { name: "claude", matches: ["cc"] }] });
    expect(agentIconUrl(agents, "claude")).toBe("/icons/claude.svg");
    expect(agentIconUrl(agents, "goose")).toBe("/icons/robots.svg");
    expect(agentIconUrl(agents, "evil")).toBe("/icons/robot.svg");
    expect(agentIconUrl(agents, "unknown")).toBe("/icons/robot.svg");
    expect(Object.keys(toSpecs(agents)[0])).toEqual(["name", "matches", "prompts"]);
  });
});
