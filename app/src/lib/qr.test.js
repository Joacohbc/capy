import { describe, expect, it } from "vitest";
import { MAX_QR_TEXT, qrPath } from "@/lib/qr.js";

describe("qr", () => {
  it("draws a capy-web URL as one SVG path of dark modules", () => {
    const url = `https://pc.tail1234.ts.net:7474/#token=${"a".repeat(64)}`;
    const qr = qrPath(url);
    expect((qr.size - 21) % 4).toBe(0);
    expect(qr.size).toBeGreaterThan(21);
    expect(qr.path).toMatch(/^M0 0h1v1h-1z/);
    // The three finder patterns make the top-left 7×7 corner dark on its border.
    expect(qr.path).toContain("M6 6h1v1h-1z");
  });

  it("is deterministic and refuses empty or oversized text", () => {
    expect(qrPath("http://127.0.0.1:7474/#token=x")).toEqual(qrPath("http://127.0.0.1:7474/#token=x"));
    expect(qrPath("")).toBe(null);
    expect(qrPath("x".repeat(MAX_QR_TEXT + 1))).toBe(null);
  });
});
