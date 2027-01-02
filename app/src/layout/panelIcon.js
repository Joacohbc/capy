// Decides the icon of a panel and of a tab: catalog name with tone, logo url or file icon.
import { mostUrgent } from "@/agents/agents.js";
import { iconUrl } from "@/icons/icons.js";
import { findPanel, panels } from "@/layout/model.js";

const KIND_ICONS = {
  settings: { name: "settings", tone: null },
  browser: { name: "globe", tone: null },
  chat: { name: "chat", tone: "--kind-chat" },
  activity: { name: "activity", tone: "--kind-activity" },
  memory: { name: "archive", tone: "--kind-memory" },
  skills: { name: "skills", tone: null },
  boards: { name: "board", tone: null },
  question: { name: "question", tone: "--kind-question" },
  board: { name: "board", tone: "--kind-board" },
};

const KINDS_WITH_OWN_ICON = new Set(["chat", "activity", "memory", "skills", "boards", "question", "board"]);

const fileName = (path) => path.split("/").pop();

export function panelIcon(panel, { agent = null, iconsReady = false } = {}) {
  if (!panel) return null;
  const { kind, state = {} } = panel;
  if (kind === "terminal") return agent?.icon ? { url: agent.icon } : { name: "terminal", tone: null };
  if (KIND_ICONS[kind]) return KIND_ICONS[kind];
  if (state.path) return iconsReady ? { url: iconUrl(fileName(state.path)) } : null;
  if (kind === "diff" && state.multi) return { name: "compare", tone: null };
  if (kind === "note") return iconsReady ? { url: iconUrl("sin-titulo.carpi") } : null;
  return null;
}

export function tabIcon(tab, { agentOf = () => null, iconsReady = false } = {}) {
  const all = panels(tab.tree);
  const focused = findPanel(tab.tree, tab.focus) ?? all[0] ?? null;
  if (!focused) return null;
  if (KINDS_WITH_OWN_ICON.has(focused.kind)) return panelIcon(focused, { agent: null, iconsReady });
  const agents = all.map((panel) => agentOf(panel)).filter(Boolean);
  const urgent = mostUrgent(agents.map((agent) => agent.state));
  const top = urgent ? agents.find((agent) => agent.state === urgent) : null;
  if (top?.icon) return { url: top.icon };
  return panelIcon(focused, { agent: agentOf(focused), iconsReady });
}
