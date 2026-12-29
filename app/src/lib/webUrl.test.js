import { describe, expect, it } from "vitest";
import { CLIPBOARD_URL, choiceFor, habitualChoice, normalizeWebUrl, rememberChoice, webHost } from "@/lib/webUrl.js";

describe("normalizeWebUrl", () => {
  it("adds http to local hosts and host:port, https to the rest", () => {
    expect(normalizeWebUrl("localhost:3000")).toBe("http://localhost:3000/");
    expect(normalizeWebUrl("127.0.0.1:8080/api")).toBe("http://127.0.0.1:8080/api");
    expect(normalizeWebUrl("devbox:5173")).toBe("http://devbox:5173/");
    expect(normalizeWebUrl("github.com/x")).toBe("https://github.com/x");
    expect(normalizeWebUrl(" https://a.dev ")).toBe("https://a.dev/");
  });

  it("rejects other schemes and junk", () => {
    expect(normalizeWebUrl("file:///etc/passwd")).toBeNull();
    expect(normalizeWebUrl("javascript://x")).toBeNull();
    expect(normalizeWebUrl("two words")).toBeNull();
    expect(normalizeWebUrl("")).toBeNull();
  });

  it("only offers clipboard text that looks like a link", () => {
    expect(CLIPBOARD_URL.test("https://a.dev/x?y=1")).toBe(true);
    expect(CLIPBOARD_URL.test("localhost:3000")).toBe(true);
    expect(CLIPBOARD_URL.test("hola mundo")).toBe(false);
  });
});

describe("per-domain launcher memory", () => {
  it("keys choices by host without www", () => {
    expect(webHost("https://www.GitHub.com/a")).toBe("github.com");
    expect(webHost("localhost:3000")).toBe("localhost");
    expect(webHost("not a url")).toBeNull();
  });

  it("recalls the last choice for the same domain only", () => {
    let memory = rememberChoice({}, "https://skills.sh/x", { browser: "vivaldi", profile: "Profile 1" });
    memory = rememberChoice(memory, "https://github.com", { browser: "chrome", profile: "Default" });
    memory = rememberChoice(memory, "skills.sh/other", { browser: "chrome", profile: "Profile 2" });
    expect(choiceFor(memory, "https://www.skills.sh/y")).toEqual({ browser: "chrome", profile: "Profile 2" });
    expect(choiceFor(memory, "https://github.com/z")).toEqual({ browser: "chrome", profile: "Default" });
    expect(choiceFor(memory, "https://example.com")).toBeNull();
    expect(choiceFor({ "a.dev": "junk" }, "https://a.dev")).toBeNull();
    expect(Object.keys(memory)).toEqual(["github.com", "skills.sh"]);
  });

  it("keeps only the newest 200 domains", () => {
    let memory = {};
    for (let i = 0; i < 205; i++) memory = rememberChoice(memory, `https://d${i}.dev`, { browser: "b", profile: "p" });
    expect(Object.keys(memory)).toHaveLength(200);
    expect(choiceFor(memory, "https://d0.dev")).toBeNull();
    expect(choiceFor(memory, "https://d204.dev")).not.toBeNull();
  });
});

describe("habitualChoice", () => {
  const browsers = [
    { id: "chrome", profiles: [{ id: "clean" }, { id: "Default" }, { id: "Profile 1" }] },
    { id: "brave", profiles: [{ id: "clean" }, { id: "Default" }] },
  ];
  const memory = { "claude.ai": { browser: "chrome", profile: "Profile 1" } };

  it("follows the domain, then the launcher, then the default profile", () => {
    expect(habitualChoice(browsers, memory, { browser: "brave", profile: "Default" }, "https://claude.ai")).toEqual({ browser: "chrome", profile: "Profile 1" });
    expect(habitualChoice(browsers, memory, { browser: "brave", profile: "Default" }, "https://a.b")).toEqual({ browser: "brave", profile: "Default" });
    expect(habitualChoice(browsers, {}, { browser: "brave", profile: "gone" }, "https://a.b")).toEqual({ browser: "brave", profile: "Default" });
    expect(habitualChoice(browsers, {}, null, "https://a.b")).toEqual({ browser: "chrome", profile: "Default" });
    const clean = { browser: "brave", profile: "clean" };
    expect(habitualChoice(browsers, { "a.b": clean }, clean, "https://a.b")).toEqual({ browser: "brave", profile: "Default" });
    expect(habitualChoice([], {}, null, "https://a.b")).toBeNull();
  });
});
