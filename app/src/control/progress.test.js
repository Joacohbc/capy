import { expect, it } from "vitest";
import { byTask, byTerminal, ofAgent, ownProgress } from "@/control/progress.js";

const one = (task, more) => ({ space: "w1", task, percent: 40, text: "tests", terminal: 7, agent: "claude", guest: null, open: true, ...more });

it("shows each task next to the agent that has it, and only while its terminal is open", () => {
  const all = byTerminal([one("T2", { guest: "tester" }), one("T1"), one("T3", { terminal: 8, guest: "other" }), one("T4", { terminal: 9, open: false })]);
  expect(all[7].map((entry) => [entry.task, entry.name])).toEqual([["T1", null], ["T2", "tester"]]);
  expect(Object.keys(all)).toEqual(["7", "8"]);
  const claude = { sessionId: 7, agent: "claude" };
  expect(ownProgress(all, [claude, { sessionId: 8, agent: "codex" }])).toEqual({ 7: { percent: 40, text: "tests" } });
  // Another agent runs now in that terminal, or the number is of another machine.
  expect(ofAgent(all, { sessionId: 7, agent: "codex" }).map((entry) => entry.task)).toEqual(["T2"]);
  expect(ofAgent(all, { ...claude, host: "pi" })).toEqual([]);
});

it("keeps the value of a task whose terminal closed, in its own Space", () => {
  expect(byTask([one("T1", { open: false }), one("T1", { space: "w2", percent: 9 })], "w1")).toEqual({ T1: { percent: 40, text: "tests" } });
});
