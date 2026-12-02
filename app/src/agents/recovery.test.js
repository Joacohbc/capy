import { describe, expect, it } from "vitest";
import { cleanConversationId, resumeArgv, shortConversationId } from "@/agents/recovery.js";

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
});
