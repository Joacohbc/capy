// What agents say about their own work with `report` (`capy ui` or MCP). Pure and in memory. The
// daemon still decides which agent runs and its state: a report adds the task, the subagents, and
// that a finished turn ended with a question.

export const MAX_SUBAGENTS = 32;

const isOver = (state) => state === "done" || state === "failed";

/** The report of a terminal after one more → `{ report }` or `{ error }`. */
export function applyReport(report, { state, text = "", subagent }) {
  const { subagents = [] } = report ?? {};
  if (!subagent) {
    if (state === "failed") return { error: "failed is for a subagent; use done" };
    const kept = { working: subagents.filter((s) => !isOver(s.state)), asking: subagents, done: [] }[state];
    return { report: { state, text, subagents: kept } };
  }
  const known = subagents.find((s) => s.name === subagent);
  const next = { name: subagent, state, text: text || (known?.text ?? "") };
  const others = known ? subagents : subagents.length < MAX_SUBAGENTS ? subagents : withoutOldestOver(subagents);
  if (!others) return { error: `capy shows up to ${MAX_SUBAGENTS} subagents; report the finished ones as done` };
  const list = known ? others.map((s) => (s === known ? next : s)) : [...others, next];
  return { report: { state: "working", text: "", ...report, subagents: list } };
}

function withoutOldestOver(subagents) {
  const i = subagents.findIndex((s) => isOver(s.state));
  return i < 0 ? null : subagents.toSpliced(i, 1);
}

/**
 * The state to show: a turn that ended with a question waits for the user. `hasQuestion`: it asked
 * in a panel that is still open.
 */
export const shownState = (state, report, hasQuestion = false) => ((hasQuestion || report?.state === "asking") && (state === "done" || state === "idle") ? "waiting" : state);

/**
 * The report once the daemon says the agent is in `next`, or null when it is void. A question is
 * answered when work starts again after the turn that asked it; until then the agent may still be
 * working, or waiting for permission to send the report itself.
 */
export function afterState(report, { sameAgent, next }) {
  if (!report || !sameAgent) return null;
  if (report.state !== "asking") return report;
  if (next === "working") return report.isTurnOver ? { state: "working", text: "", subagents: report.subagents } : report;
  return next === "waiting" || report.isTurnOver ? report : { ...report, isTurnOver: true };
}
