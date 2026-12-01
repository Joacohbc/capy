// Esc in build mode: closes what is open on top of the toolbar (the structures menu, the name
// field), else leaves build mode at once; the stamp and the selection go away with it.

/** @returns {"menu" | "naming" | "exit"} */
export function escapeAction({ menuOpen = false, naming = null } = {}) {
  if (menuOpen) return "menu";
  if (naming !== null) return "naming";
  return "exit";
}
