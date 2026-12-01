import { describe, expect, it } from "vitest";
import { expandHome, splitPath } from "@/palette/files.js";

describe("path helpers", () => {
  it("expands ~ and splits folder and prefix", () => {
    expect(expandHome("~/src", "/home/u")).toBe("/home/u/src");
    expect(expandHome("~", "/home/u")).toBe("/home/u");
    expect(expandHome("/etc", "/home/u")).toBe("/etc");
    expect(splitPath("/home/u/pro")).toEqual({ dir: "/home/u", prefix: "pro" });
    expect(splitPath("/etc")).toEqual({ dir: "/", prefix: "etc" });
    expect(splitPath("/home/u/")).toEqual({ dir: "/home/u", prefix: "" });
  });
});
