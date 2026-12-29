import { describe, expect, it } from "vitest";
import { DEFAULT_AGENTS, parseAgents, toSpecs } from "@/agents/agents.js";
import { CATALOG } from "@/agents/catalog.js";
import { explainReport } from "@/agents/explain.js";

describe("rules sent to the daemon", () => {
  it("sends every built-in agent with the rules of the catalogue", () => {
    const specs = toSpecs(DEFAULT_AGENTS);
    expect(specs.map((s) => s.name)).toEqual(CATALOG.map((a) => a.id));
    for (const [i, spec] of specs.entries()) {
      expect(Object.keys(spec).sort()).toEqual(["matches", "name", "prompts", "rules", "rules_version"]);
      expect(spec.rules).toEqual(CATALOG[i].rules);
      expect(spec.rules_version).toBe(CATALOG[i].rulesVersion);
    }
  });

  it("keeps the rules of a built-in the user changed and gives none to a custom agent", () => {
    const agents = parseAgents({ agents: [{ name: "claude", matches: ["cc"], prompts: ["Sure?"], rules: [] }, { name: "gemini", rules: CATALOG[0].rules }] });
    const [claude, gemini] = ["claude", "gemini"].map((name) => toSpecs(agents).find((s) => s.name === name));
    expect(claude).toEqual({ name: "claude", matches: ["cc"], prompts: ["Sure?"], rules_version: CATALOG[0].rulesVersion, rules: CATALOG[0].rules });
    expect(gemini).toEqual({ name: "gemini", matches: ["gemini"], prompts: [], rules_version: "", rules: [] });
  });
});

describe("explaining an agent's state", () => {
  const report = { agent: "claude", state: "Waiting", rule: "waiting_dialog", rules_version: "2026-12-29", conversation_source: "process" };

  it("has a line per fact", () => {
    const text = explainReport(report, { host: null });
    expect(text.trim().split("\n")).toHaveLength(6);
    for (const value of ["claude", "waiting_dialog", "2026-12-29", "este equipo"]) expect(text).toContain(value);
  });

  it("says what decided when there is no rule, no version and no conversation", () => {
    const text = explainReport({ ...report, rule: null, rules_version: "", conversation_source: null }, { host: null });
    expect(text.trim().split("\n")).toHaveLength(6);
    expect(text).not.toMatch(/null|undefined|waiting_dialog/);
  });

  it("shows unknown sources as they come and never names the machine", () => {
    const text = explainReport({ ...report, conversation_source: "telepathy" }, { host: "my-server.example.com" });
    expect(text).toContain("telepathy");
    expect(text).toContain("equipo remoto");
    expect(text).not.toContain("my-server");
  });
});
