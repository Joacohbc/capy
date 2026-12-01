import { describe, expect, it } from "vitest";
import { CLIPBOARD_URL, normalizeWebUrl } from "@/lib/webUrl.js";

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
