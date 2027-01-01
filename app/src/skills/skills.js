// Pure grouping and filtering of the skills and agents list.

const GROUPS = [
  { id: "space-skill", scope: "space", kind: "skill" },
  { id: "space-agent", scope: "space", kind: "agent" },
  { id: "user-skill", scope: "user", kind: "skill" },
  { id: "user-agent", scope: "user", kind: "agent" },
];

const normalize = (text) => text.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();

/** The groups that have something, with the files that match every word of `query`. */
export function groupFiles(files, query = "") {
  const words = normalize(query).split(/\s+/).filter(Boolean);
  const isFound = (file) => {
    const text = normalize(`${file.name} ${file.description}`);
    return words.every((word) => text.includes(word));
  };
  const found = files.filter(isFound);
  return GROUPS
    .map((group) => ({ ...group, files: found.filter((file) => file.scope === group.scope && file.kind === group.kind) }))
    .filter((group) => group.files.length);
}
