import { expect, it } from "vitest";
import { spaceIconUrl } from "@/layout/spaceBadge.js";

it("keeps the Material icon that the user chose for a Space", () => {
  expect(spaceIconUrl({ icon: "docker" })).toBe("/icons/docker.svg");
  expect(spaceIconUrl({ icon: "../x" })).toBeNull();
  expect(spaceIconUrl({})).toBeNull();
});
