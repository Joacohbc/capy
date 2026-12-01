// Process-wide editor services shared by every EditorPanel.
import { HIBERNATE_AFTER_MS, StateCache } from "@/editor/states.js";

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
