// @vitest-environment node
import { describe, expect, it } from "vitest";
import { CATALOG } from "@/agents/catalog.js";
import { ID, planLib } from "@/agents/move-skill.fixture.js";

describe("agent catalogue", () => {
  it("matches the agents, programs, session env and resume argv known to capy-move-to-machine", () => {
    expect(Object.keys(planLib.AGENTS).sort()).toEqual(CATALOG.map((agent) => agent.id).sort());
    for (const agent of CATALOG) {
      const spec = planLib.AGENTS[agent.id];
      expect(spec.program, agent.id).toBe(agent.resume.id[0]);
      expect(agent.resume.last[0], agent.id).toBe(spec.program);
      expect(spec.env, agent.id).toBe(agent.sessionEnv);
      const expected = agent.resume.id.map((token) => (token === "{id}" ? ID : token));
      const actual = spec.resume(ID, "prompt");
      expect(actual.slice(0, expected.length), agent.id).toEqual(expected);
      const tail = actual.slice(expected.length);
      expect(tail.at(-1), agent.id).toBe("prompt");
      expect(tail.length, agent.id).toBe(["agy", "opencode"].includes(agent.id) ? 2 : 1);
    }
  });
});
