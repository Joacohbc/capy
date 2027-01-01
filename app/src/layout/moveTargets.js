// Where a panel can go from its «Mover a…» menu, in the order that the menu shows.
import { findPanel, panels } from "@/layout/model.js";
import { barTabs } from "@/layout/workspace.js";

/** The side bar (or out of it), a new tab, and every other tab of the Space: `{ id, target, tab }` for `movePanel`. */
export function moveTargets(space, panelId) {
  const source = space.tabs.find((tab) => findPanel(tab.tree, panelId));
  if (!source) return [];
  // Out of the bar, a panel goes to the tab in view.
  const here = source.pinned ? space.activeTab : source.id;
  return [
    source.pinned ? { id: "unpin", target: { kind: "tab", tabId: here }, tab: null } : { id: "pinned", target: { kind: "pinned" }, tab: null },
    ...(source.pinned || panels(source.tree).length > 1 ? [{ id: "newTab", target: { kind: "newTab", spaceId: space.id }, tab: null }] : []),
    ...barTabs(space).filter((tab) => tab.id !== here).map((tab) => ({ id: tab.id, target: { kind: "tab", tabId: tab.id }, tab })),
  ];
}
