// Unsaved buffers handed to compare panels. Kept in memory only (never persisted) and bounded.
const MAX_COMPARES = 10;

export const compareTexts = {
  map: new Map(),
  get(id) { return this.map.get(id); },
  set(id, text) {
    this.map.delete(id);
    this.map.set(id, text);
    while (this.map.size > MAX_COMPARES) this.map.delete(this.map.keys().next().value);
  },
  delete(id) { this.map.delete(id); },
};
