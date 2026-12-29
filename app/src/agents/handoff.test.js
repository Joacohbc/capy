import { describe, expect, it } from "vitest";
import { handoffLine, handoffTargets } from "@/agents/handoff.js";

describe("handoffLine", () => {
  it("resumes the conversation, or the folder's latest one without an id", () => {
    expect(handoffLine("claude", "abc-1")).toBe("claude --resume abc-1");
    expect(handoffLine("codex", null)).toBe("codex resume --last");
  });

  it("keeps the configuration folder of the origin", () => {
    expect(handoffLine("claude", "abc-1", "/home/u/.claude2")).toBe("env CLAUDE_CONFIG_DIR='/home/u/.claude2' claude --resume abc-1");
  });

  it("drops unsafe ids and has nothing for agents that cannot resume", () => {
    expect(handoffLine("claude", "x; rm -rf ~")).toBe("claude --continue");
    expect(handoffLine("mystery", "x")).toBeNull();
  });
});

describe("handoffTargets", () => {
  const spaces = [
    { id: "a", name: "Here", cwd: "/w/a" },
    { id: "b", name: "Also here", cwd: "/w/b" },
    { id: "c", name: "Pi", cwd: "/home/pi/w", host: "pi" },
  ];
  it("offers only the other Spaces of the same machine, keeping the agent's folder", () => {
    expect(handoffTargets(spaces, { spaceId: "a", host: null, cwd: "/w/a/sub" })).toEqual([{ id: "b", name: "Also here", host: null, cwd: "/w/a/sub" }]);
    expect(handoffTargets(spaces, { spaceId: "c", host: "pi", cwd: "/home/pi/w" })).toEqual([]);
  });
});
