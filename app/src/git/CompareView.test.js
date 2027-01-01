// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke, listen: async () => () => {}, isWebMode: () => false, isTauriRuntime: () => true }));

import CompareView from "@/git/CompareView.svelte";

const CHECKS = [
  { state: "success", name: "ok", workflow: "ci", url: "" },
  { state: "failure", name: "bad", workflow: "ci", url: "" },
  { state: "pending", name: "wait", workflow: "ci", url: "" },
  { state: "skipped", name: "skip", workflow: "ci", url: "" },
  { state: "neutral", name: "info", workflow: "ci", url: "" },
];
let shown = null;
beforeEach(() => {
  mocks.invoke.mockReset().mockImplementation(async (command) => {
    if (command === "git_refs") return ["main", "feat"];
    if (command === "git_compare_files") return { files: [], commits: 0, log: [] };
    if (command === "gh_pr_info") return { author: "a", createdAt: "2027-01-01T00:00:00Z", reviewDecision: null, mergeState: "CLEAN", commitCount: 1, firstCommit: null, lastCommit: null, checks: CHECKS };
    return null;
  });
});
afterEach(() => {
  if (shown) unmount(shown);
  shown = null;
  document.body.replaceChildren();
});

it("draws every PR check and count with a catalog icon, not a character", async () => {
  const target = document.body.appendChild(document.createElement("div"));
  const model = { base: "main", head: "feat", threeDot: false, pr: { number: 1, title: "PR", url: "", baseRefName: "main", headRefName: "feat" }, prOpen: true, checksOpen: true, prCommitsOpen: false };
  shown = mount(CompareView, { target, props: { root: "/repo", model } });
  flushSync();
  await vi.waitFor(() => expect(target.querySelectorAll(".line.check .ck")).toHaveLength(CHECKS.length));
  for (const icon of target.querySelectorAll(".line.check .ck, .counts .ck")) {
    expect(icon.querySelector("svg path")?.getAttribute("d"), icon.className).toMatch(/^M/);
    expect(icon.textContent).not.toMatch(/[✓✕●–○]/);
  }
});
