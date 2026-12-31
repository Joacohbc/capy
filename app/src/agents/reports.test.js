import { describe, expect, it } from "vitest";
import { afterState, applyReport, MAX_SUBAGENTS, shownState } from "@/agents/reports.js";

const after = (...list) => list.reduce((report, args) => applyReport(report, args).report, undefined);
const follow = (report, ...states) => states.reduce((r, next) => afterState(r, { sameAgent: true, next }), report);

describe("applyReport", () => {
  it("keeps the task while subagents change", () => {
    const report = after({ state: "working", text: "Refactor" }, { state: "working", subagent: "tests", text: "unit" }, { state: "done", subagent: "tests" });
    expect(report).toEqual({ state: "working", text: "Refactor", subagents: [{ name: "tests", state: "done", text: "unit" }] });
  });

  it("drops finished subagents with a new task, and all of them at the end", () => {
    const report = after({ state: "done", subagent: "a" }, { state: "failed", subagent: "b" }, { state: "working", subagent: "c" }, { state: "working", text: "Next" });
    expect(report.subagents.map((s) => s.name)).toEqual(["c"]);
    expect(after(report, { state: "done" }) && applyReport(report, { state: "done", text: "ok" }).report).toEqual({ state: "done", text: "ok", subagents: [] });
  });

  it("has a limit that only running subagents can fill", () => {
    const names = Array.from({ length: MAX_SUBAGENTS }, (_, i) => `s${i}`);
    const full = after(...names.map((subagent) => ({ state: "working", subagent })));
    expect(applyReport(full, { state: "working", subagent: "more" }).error).toMatch(/up to 32/);
    const { report } = applyReport(applyReport(full, { state: "done", subagent: "s3" }).report, { state: "working", subagent: "more" });
    expect([report.subagents.length, report.subagents.some((s) => s.name === "s3")]).toEqual([MAX_SUBAGENTS, false]);
  });

  it("refuses a failed main agent", () => expect(applyReport(undefined, { state: "failed" }).error).toBeTruthy());
});

describe("a question", () => {
  const asking = after({ state: "asking", text: "Which one?" });

  it("turns the end of the turn into waiting, and nothing else", () => {
    expect(["working", "waiting", "done", "idle"].map((s) => shownState(s, asking))).toEqual(["working", "waiting", "waiting", "waiting"]);
    expect(shownState("done", after({ state: "done" }))).toBe("done");
    expect(shownState("done", undefined)).toBe("done");
  });

  it("lasts until work starts again after that turn", () => {
    expect(follow(asking, "working", "waiting", "working").state).toBe("asking");
    expect(follow(asking, "done", "idle").state).toBe("asking");
    expect(follow(asking, "done", "idle", "working")).toEqual({ state: "working", text: "", subagents: [] });
  });

  it("goes away with the agent", () => expect(afterState(asking, { sameAgent: false, next: "idle" })).toBeNull());
});

it("a question open in a panel waits for the user once the turn is over", () => {
  expect(["working", "waiting", "done", "idle"].map((state) => shownState(state, undefined, true))).toEqual(["working", "waiting", "waiting", "waiting"]);
});
