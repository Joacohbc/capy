import { describe, expect, it } from "vitest";
import { cleanConversationId, resumeArgv, resumeCommand, shortConversationId } from "@/agents/recovery.js";

describe("agent recovery", () => {
  it("builds argv with conversation id or fallback flag per supported agent", () => {
    const id = "ea76772b-dbb3-4faf-a83f-9ce3154b3c1d";
    expect(resumeArgv("claude", id)).toEqual(["claude", "--resume", id]);
    expect(resumeArgv("claude", null)).toEqual(["claude", "--continue"]);
    expect(resumeArgv("agy", id)).toEqual(["agy", "--conversation", id]);
    expect(resumeArgv("agy", null)).toEqual(["agy", "--continue"]);
    expect(resumeArgv("codex", id)).toEqual(["codex", "resume", id]);
    expect(resumeArgv("codex", null)).toEqual(["codex", "resume", "--last"]);
    expect(resumeArgv("opencode", "ses_123")).toEqual(["opencode", "--session", "ses_123"]);
    expect(resumeArgv("opencode", null)).toEqual(["opencode", "--continue"]);
    expect(resumeArgv("aider", null)).toEqual(["aider", "--restore-chat-history"]);
    expect(resumeArgv("unknown", id)).toBeNull();
  });

  it("rejects unsafe conversation ids and falls back to continue", () => {
    expect(cleanConversationId("--flag")).toBeNull();
    expect(cleanConversationId("a; rm -rf /")).toBeNull();
    expect(cleanConversationId("x".repeat(129))).toBeNull();
    expect(resumeArgv("claude", "--bad")).toEqual(["claude", "--continue"]);
    expect(shortConversationId("ea76772b-dbb3-4faf-a83f-9ce3154b3c1d")).toBe("ea76772b…");
    expect(shortConversationId("abc123")).toBe("abc123");
  });

  it("types the resume command into the user's shell so it inherits the profile's PATH", () => {
    const id = "b72449e0-bb0d-4d2b-aec1-e1c0e35f98a9";
    expect(resumeCommand("claude", id)).toBe(`claude --resume ${id}`);
    expect(resumeCommand("codex", null)).toBe("codex resume --last");
    expect(resumeCommand("claude", "a; rm -rf /")).toBe("claude --continue");
    expect(resumeCommand("unknown", id)).toBeNull();
  });
});
