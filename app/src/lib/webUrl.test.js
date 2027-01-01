import { describe, expect, it } from "vitest";
import { CLIPBOARD_URL, choiceFor, habitualChoice, normalizeWebUrl, rememberChoice, secureLink, urlsInText, webHost } from "@/lib/webUrl.js";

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

  it("rejects mailto, javascript and ftp while keeping local hosts on http", () => {
    for (const bad of ["mailto:a@b.c", "mailto:123@b.c", "user:12x@a.b", "javascript:alert(1)", "ftp://a.b"]) expect(normalizeWebUrl(bad), bad).toBeNull();
    expect(normalizeWebUrl("localhost:3000")).toBe("http://localhost:3000/");
    expect(normalizeWebUrl("devbox:5173")).toBe("http://devbox:5173/");
  });

  it("only offers clipboard text that looks like a link", () => {
    expect(CLIPBOARD_URL.test("https://a.dev/x?y=1")).toBe(true);
    expect(CLIPBOARD_URL.test("localhost:3000")).toBe(true);
    expect(CLIPBOARD_URL.test("hola mundo")).toBe(false);
  });
});

describe("links in text", () => {
  it("finds http(s) addresses without trailing sentence punctuation", () => {
    const text = "see https://a.b/c). and http://x.y, end";
    expect(urlsInText(text).map(({ from, to }) => text.slice(from, to))).toEqual(["https://a.b/c", "http://x.y"]);
  });

  it("keeps the brackets a link opened, and drops the rest of its end", () => {
    const uris = (text) => urlsInText(text).map((l) => l.uri);
    expect(uris("(https://a.b/x_(y)).")).toEqual(["https://a.b/x_(y)"]);
    expect(uris("[https://a.b/x]!), {https://a.b/?q={1}}")).toEqual(["https://a.b/x", "https://a.b/?q={1}"]);
    expect(uris("https://... https://")).toEqual([]);
  });

  it("does not stop the window on a hostile text, nor cuts a huge link", () => {
    const line = `https://a.b/${")".repeat(2000)}\n`;
    const start = performance.now();
    expect(urlsInText(line.repeat(500))).toHaveLength(500);
    expect(urlsInText(`https://a.b/${")".repeat(200_000)} https://a.b/${".".repeat(200_000)}`)).toEqual([]);
    expect(performance.now() - start).toBeLessThan(1000);
  });

  it("takes a local address followed by a search or a hash as local", () => {
    expect(normalizeWebUrl("localhost:3000?x=1")).toBe("http://localhost:3000/?x=1");
    expect(normalizeWebUrl("devbox:5173#a")).toBe("http://devbox:5173/#a");
  });

  it("makes links secure except those of this machine", () => {
    expect(secureLink("http://a.b/x")).toBe("https://a.b/x");
    expect(secureLink("http://localhost.evil.com/")).toBe("https://localhost.evil.com/");
    expect(secureLink("http://0.0.0.0:3000/")).toBe("https://0.0.0.0:3000/");
    for (const unchanged of ["http://localhost:3000/x", "http://127.0.0.1/", "http://[::1]:5/", "http://localhost:3000?x=1", "http://127.0.0.1:8888#a", "HTTP://LOCALHOST/", "https://a.b", "mailto:a@b.c"]) expect(secureLink(unchanged), unchanged).toBe(unchanged);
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
