// Context for the palette command that focuses the current table column's resize handle.

import { findPanel } from "@/layout/model.js";

export const TABLE_RESIZE_COMMAND = "table.resizeColumn";
export const TABLE_RESIZE_PANEL_KINDS = Object.freeze(["note", "markdown"]);

export function tableResizePanel(tree, focusId) {
  const panel = findPanel(tree, focusId);
  return panel && TABLE_RESIZE_PANEL_KINDS.includes(panel.kind) ? panel : null;
}
