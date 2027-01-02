// Pure grouping and filtering of the skills and agents list.

import { CATALOG } from "@/agents/catalog.js";

const GROUPS = [
  { id: "space-skill", scope: "space", kind: "skill" },
  { id: "space-agent", scope: "space", kind: "agent" },
  { id: "user-skill", scope: "user", kind: "skill" },
  { id: "user-agent", scope: "user", kind: "agent" },
  { id: "bundled", scope: "bundled" },
];

const normalize = (text) => text.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();

const isReadBy = ({ readers = [] }, agent) => readers.some((reader) => reader.agent === agent);

/** The groups that have something, with the files that match every word of `query` and that `agent` reads, if there is one. */
export function groupFiles(files, query = "", agent = null) {
  const words = normalize(query).split(/\s+/).filter(Boolean);
  const isFound = (file) => {
    const text = normalize(`${file.name} ${file.description}`);
    return words.every((word) => text.includes(word)) && (!agent || isReadBy(file, agent));
  };
  const found = files.filter(isFound);
  return GROUPS
    .map((group) => ({
      ...group,
      files: found.filter((file) => file.scope === group.scope && (!group.kind || file.kind === group.kind)),
    }))
    .filter((group) => group.files.length);
}

/** The agents that read a file, in the order they came, each one with its folders. */
export function readersOf({ readers = [] }) {
  const byAgent = new Map();
  for (const { agent, folder } of readers) byAgent.set(agent, [...(byAgent.get(agent) ?? []), folder]);
  return [...byAgent].map(([agent, folders]) => ({ agent, folders }));
}

/** The agents that read at least one file, in the order of the catalogue. */
export const agentsOf = (files) => CATALOG.map(({ id }) => id).filter((id) => files.some((file) => isReadBy(file, id)));
