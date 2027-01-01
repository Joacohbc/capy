// Process-wide editor services shared by every EditorPanel.
import { Compartment } from "@codemirror/state";
import { HIBERNATE_AFTER_MS, StateCache } from "@/editor/states.js";

/**
 * Compartments shared by every editor view. A parked state only accepts reconfigure effects
 * from the compartment instances it was built with, so they must outlive each EditorPanel.
 */
export const compartments = {
  /** What calls the component on screen: a parked state still has the one of the destroyed component. */
  panel: new Compartment(),
  language: new Compartment(),
  theme: new Compartment(),
  options: new Compartment(),
  readOnly: new Compartment(),
  vim: new Compartment(),
};

export const stateCache = new StateCache();

let sweepTimer = null;

/** Parks a state and schedules the hibernation sweep (no timer runs while nothing is parked). */
export function parkState(panelId, entry) {
  stateCache.park(panelId, entry);
  if (sweepTimer) return;
  sweepTimer = setTimeout(function sweep() {
    stateCache.sweep();
    sweepTimer = stateCache.size ? setTimeout(sweep, HIBERNATE_AFTER_MS) : null;
  }, HIBERNATE_AFTER_MS + 1000);
}

export function fileName(path) {
  return path.split("/").pop() || path;
}

/** The name in a tab: every skill is a `SKILL.md`, and only its folder tells them apart. */
export function tabName(path) {
  const name = fileName(path);
  return name === "SKILL.md" ? path.split("/").slice(-2).join("/") : name;
}
