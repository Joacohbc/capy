import { describe, expect, it } from "vitest";
import { handoffPlan, handoffTargets, packageLine } from "@/agents/handoff.js";

const PATH = "/tmp/capy-prompts/handoff-1700000000/prompt.md";

describe("handoffPlan", () => {
  it("resumes the conversation on the same machine", () => {
    expect(handoffPlan({ agent: "claude", conversationId: "abc-1", fromHost: null, toHost: null })).toEqual({ mode: "resume", line: "claude --resume abc-1" });
    expect(handoffPlan({ agent: "codex", conversationId: null, fromHost: "pi", toHost: "pi" })).toEqual({ mode: "resume", line: "codex resume --last" });
  });

  it("uses a package across machines, where the history is not", () => {
    expect(handoffPlan({ agent: "claude", conversationId: "abc-1", fromHost: null, toHost: "pi" })).toEqual({ mode: "package", reason: "crossHost" });
  });

  it("uses a package for agents it cannot resume, and drops unsafe ids", () => {
    expect(handoffPlan({ agent: "mystery", conversationId: "x", fromHost: null, toHost: null })).toEqual({ mode: "package", reason: "noResume" });
    expect(handoffPlan({ agent: "claude", conversationId: "x; rm -rf ~", fromHost: null, toHost: null }).line).toBe("claude --continue");
  });
});

describe("packageLine", () => {
  it("starts agents that take a prompt with it, quoted", () => {
    expect(packageLine("claude", PATH, "Lee {path} y sigue")).toBe(`claude 'Lee ${PATH} y sigue'`);
    expect(packageLine("gemini", PATH, "Lee {path}")).toBe(`gemini -i 'Lee ${PATH}'`, "interactive, not a one-shot run");
    expect(packageLine("constructor", PATH, "x")).toBe("# x");
  });

  it("cannot be broken out of by the prompt text", () => {
    expect(packageLine("claude", PATH, "it's {path}\nrm -rf ~")).toBe(`claude 'it s ${PATH} rm -rf ~'`);
  });

  it("leaves a comment for other agents, and refuses paths capy did not write", () => {
    expect(packageLine("aider", PATH, "Lee {path}")).toBe(`# Lee ${PATH}`);
    expect(packageLine("claude", "/home/u/.bashrc", "{path}")).toBeNull();
    expect(packageLine("claude", "/tmp/capy-prompts/../x/prompt.md", "{path}")).toBeNull();
  });
});

describe("handoffTargets", () => {
  const spaces = [
    { id: "a", name: "Here", cwd: "/w/a" },
    { id: "b", name: "Also here", cwd: "/w/b" },
    { id: "c", name: "Pi", cwd: "/home/pi/w", host: "pi" },
  ];
  it("offers the other Spaces; on the same machine the agent keeps its folder", () => {
    expect(handoffTargets(spaces, { spaceId: "a", host: null, cwd: "/w/a/sub" })).toEqual([
      { id: "b", name: "Also here", host: null, cwd: "/w/a/sub" },
      { id: "c", name: "Pi", host: "pi", cwd: "/home/pi/w" },
    ]);
  });
});
