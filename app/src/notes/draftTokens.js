// Pure draft-token helpers shared by CapyHost and App's close cleanup (no editor/backend imports).

/** Stable draft token per document path and SSH host (`[A-Za-z0-9_-]`, never the path or a pid). */
export function draftTokenFor(path, remoteHost = null) {
  const key = `${remoteHost || "local"}\0${path ? String(path) : "untitled"}`;
  let h1 = 0x811c9dc5;
  let h2 = 0x9e3779b9;
  for (let i = 0; i < key.length; i += 1) {
    const code = key.charCodeAt(i);
    h1 = Math.imul(h1 ^ code, 0x01000193) >>> 0;
    h2 = Math.imul(h2 ^ code, 0x85ebca6b) >>> 0;
  }
  return `draft-${h1.toString(16).padStart(8, "0")}${h2.toString(16).padStart(8, "0")}`;
}

function untitledDraftToken(sequence, panelToken) {
  const suffix = String(panelToken ?? "session").replace(/[^A-Za-z0-9_-]/g, "-").slice(0, 80);
  return `draft-u-${sequence}-${suffix}`;
}

/** Draft token of a note panel, derived from its saved path and Space host (or its panel id). */
export function draftTokenForNotePanel(panel, remoteHost = null) {
  const path = panel?.state?.path ?? "";
  return path ? draftTokenFor(path, remoteHost) : untitledDraftToken(1, panel?.id ?? "session");
}

/**
 * Token whose draft must be cleared when a closing note panel was never mounted (inactive tab or
 * Space). Returns null when another live note panel shares the same saved path and host, because
 * its draft belongs to both panels.
 */
export function draftTokenToClear(panel, remoteHost = null, livePanels = []) {
  if (!panel || panel.kind !== "note") return null;
  const path = panel.state?.path ?? "";
  const host = remoteHost || null;
  if (path && livePanels.some((entry) => {
    const other = entry?.panel ?? entry;
    const otherHost = entry?.remoteHost ?? entry?.host ?? entry?.space?.host ?? null;
    return other && other.id !== panel.id && other.kind === "note"
      && other.state?.path === path && (otherHost || null) === host;
  })) return null;
  return draftTokenForNotePanel(panel, remoteHost);
}
