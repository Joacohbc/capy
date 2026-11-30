// Keeps editor states (document + undo history) for panels whose view is unmounted, and drops
// clean ones after they stay hidden long enough (hibernation). Dirty states are never dropped.

export const HIBERNATE_AFTER_MS = 45_000;

export class StateCache {
  #entries = new Map();

  park(panelId, entry, now = Date.now()) {
    this.#entries.set(panelId, { ...entry, hiddenAt: now });
  }

  take(panelId) {
    const entry = this.#entries.get(panelId) ?? null;
    this.#entries.delete(panelId);
    return entry;
  }

  peek(panelId) {
    return this.#entries.get(panelId) ?? null;
  }

  drop(panelId) {
    this.#entries.delete(panelId);
  }

  /** Removes clean states hidden for at least `HIBERNATE_AFTER_MS`; returns the hibernated ids. */
  sweep(now = Date.now()) {
    const dropped = [];
    for (const [id, entry] of this.#entries) {
      if (!entry.dirty && now - entry.hiddenAt >= HIBERNATE_AFTER_MS) {
        this.#entries.delete(id);
        dropped.push(id);
      }
    }
    return dropped;
  }

  /** Drops entries for panels that no longer exist in the workspace. */
  retain(liveIds) {
    for (const id of this.#entries.keys()) if (!liveIds.has(id)) this.#entries.delete(id);
  }

  get size() {
    return this.#entries.size;
  }

  isDirty(panelId) {
    return Boolean(this.#entries.get(panelId)?.dirty);
  }
}
