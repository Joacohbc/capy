// Palette commands that `capy ui run` and the MCP tool may run: they only show or hide parts of the
// window. A new command is not allowed until it is added here. Never add one that closes, deletes,
// writes, changes settings, restarts, uses git to change something or needs an answer.
export const CONTROLLED_COMMANDS = new Set([
  "agents.open",
  "explorer.collapseAll",
  "git.compare",
  "git.history",
  "git.prs",
  "git.refresh",
  "git.stash",
  "mode.toggle",
  "nav.toggle",
  "sidebar.left.toggle",
  "sidebar.pinned.toggle",
  "sidebar.right.toggle",
]);
