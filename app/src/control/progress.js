// How far the tasks in progress are, as the agents tell it (`tasks_progress`).

/** What each open terminal is doing: `{ [terminal]: [{ name, agent, percent, text, task, space }] }`. `name` is the guest's, or null. */
export function byTerminal(tasks) {
  const all = {};
  for (const { terminal, guest, agent, percent, text, task, space } of tasks.filter((one) => one.open)) (all[terminal] ??= []).push({ name: guest ?? null, agent, percent, text, task, space });
  // Those of the agent itself before those of who it invited.
  for (const list of Object.values(all)) list.sort((a, b) => Number(a.name !== null) - Number(b.name !== null));
  return all;
}

/** Those of an agent of the list and of who it invited: another agent may run now in its terminal. */
export const ofAgent = (all, { host, sessionId, agent }) => (host ? [] : (all[sessionId] ?? []).filter((one) => one.name !== null || one.agent === agent));

/** The first one of each agent itself, by its terminal, for `capy ui agents`. */
export function ownProgress(all, agents) {
  const own = agents.map((entry) => [entry, ofAgent(all, entry)[0]]).filter(([, one]) => one?.name === null);
  return Object.fromEntries(own.map(([{ sessionId }, { percent, text }]) => [sessionId, { percent, text }]));
}

/** Of the tasks of a Space: `{ [id]: { percent, text } }`, also after their terminal closed. */
export const byTask = (tasks, space) => Object.fromEntries(tasks.filter((one) => one.space === space).map(({ task, percent, text }) => [task, { percent, text }]));
