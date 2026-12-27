import { describe, expect, it } from "vitest";
import { agentIconUrl, closeAgentsPrompt, DEFAULT_AGENTS, mostUrgent, toSpecs, normalizeState, parseAgents, shouldNotify } from "@/agents/agents.js";
import { MAX_USED_AGENTS, launchCommand, launchMenu, launchProgram, launchPrograms, recordAgentUse } from "@/agents/launch.js";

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

describe("closing terminals with running agents", () => {
  it("asks only when an agent runs, naming it or listing several", () => {
    expect(closeAgentsPrompt([])).toBeNull();
    expect(closeAgentsPrompt(["claude"]).message).toContain("claude");
    const several = closeAgentsPrompt(["claude", "codex"]);
    expect(several.message).toContain("2");
    expect(several.detail).toBe("claude\ncodex");
  });
});

describe("new-tab launch menu", () => {
  const agents = parseAgents({ agents: [{ name: "aider", launch: false }, { name: "goose", command: "goose session" }] });

  it("reads command and launch from agents.json without touching detection", () => {
    expect(launchCommand(agents.find((a) => a.name === "goose"))).toBe("goose session");
    expect(launchCommand(agents.find((a) => a.name === "cursor"))).toBe("cursor-agent");
    expect(launchCommand({ name: "x" })).toBe("x");
    expect(toSpecs(agents).every((s) => !("command" in s) && !("launch" in s))).toBe(true);
  });

  it("offers agents used on the machine first, the rest after, never launch:false", () => {
    const { used, more } = launchMenu(agents, ["codex", "aider", "missing", "claude", "codex"]);
    expect(used.map((a) => a.name)).toEqual(["codex", "claude"]);
    expect(more.map((a) => a.name)).not.toContain("aider");
    expect(more.map((a) => a.name)).not.toContain("claude");
    expect(more[0].name).toBe("agy");
    expect(launchMenu(agents).used).toEqual([]);
    expect(launchMenu(agents, "corrupt").used).toEqual([]);
  });

  it("offers only agents whose program is installed on the machine", () => {
    expect(launchProgram(agents.find((a) => a.name === "goose"))).toBe("goose");
    expect(launchPrograms(agents)).toContain("cursor-agent");
    expect(launchPrograms(agents)).not.toContain("aider");
    const { used, more } = launchMenu(agents, ["cursor", "claude"], ["claude", "codex", "goose"]);
    expect(used.map((a) => a.name)).toEqual(["claude"]);
    expect(more.map((a) => a.name)).toEqual(["codex", "goose"]);
    expect(launchMenu(agents, [], []).more).toEqual([]);
    expect(launchMenu(agents, [], null).more.length).toBeGreaterThan(3);
  });

  it("records use per machine, most recent first, capped, without rewriting when unchanged", () => {
    let usedBy = recordAgentUse({}, null, "claude");
    usedBy = recordAgentUse(usedBy, null, "codex");
    usedBy = recordAgentUse(usedBy, "server", "agy");
    expect(usedBy).toEqual({ "": ["codex", "claude"], server: ["agy"] });
    expect(recordAgentUse(usedBy, null, "codex")).toBe(usedBy);
    expect(recordAgentUse(usedBy, null, "claude")[""]).toEqual(["claude", "codex"]);
    const many = Array.from({ length: MAX_USED_AGENTS + 3 }, (_, i) => `a${i}`).reduce((acc, n) => recordAgentUse(acc, null, n), {});
    expect(many[""]).toHaveLength(MAX_USED_AGENTS);
    expect(recordAgentUse(undefined, null, "")).toEqual({});
  });
});
