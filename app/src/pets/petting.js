// Petting mode (.docs/domain-model.md §6): rubbing the pointer back and forth over a pet pets it.
// Pure: the layer keeps the pointer samples over each pet and asks whether they make a rub.

/** Only the last WINDOW_MS of samples count; a stroke must travel MIN_STROKE px before it turns. */
export const WINDOW_MS = 700;
const MIN_STROKE = 4;
/** Turns of direction (with real strokes in between) that make a rub. */
const TURNS = 3;

/** Whether pointer samples `[{ x, t }]` (t in ms) over a pet are a rub at time `now`. */
export function petGesture(samples, now) {
  const recent = samples.filter((s) => now - s.t <= WINDOW_MS);
  let turns = 0;
  let dir = 0;
  let from = recent[0]?.x;
  for (const { x } of recent.slice(1)) {
    const d = x - from;
    if (Math.abs(d) < MIN_STROKE) continue;
    const next = Math.sign(d);
    if (dir && next !== dir) turns++;
    dir = next;
    from = x;
  }
  return turns >= TURNS;
}

/** Keeps the samples a rub can still use, plus the new one. */
export const addSample = (samples, x, t) => [...samples.filter((s) => t - s.t <= WINDOW_MS), { x, t }];
