// Subsequence fuzzy matcher with bonuses for word starts and consecutive runs.

const BOUNDARY = /[\s\-_./:@]/;

/** Returns `{ score, positions }` or null when `query` is not a subsequence of `text`. */
export function fuzzyMatch(query, text) {
  if (!query) return { score: 0, positions: [] };
  const q = query.toLowerCase();
  const t = text.toLowerCase();
  const positions = [];
  let score = 0;
  let from = 0;
  let previous = -2;
  for (const ch of q) {
    if (ch === " ") continue;
    const at = t.indexOf(ch, from);
    if (at < 0) return null;
    let gain = 1;
    if (at === 0 || BOUNDARY.test(text[at - 1]) || (text[at] !== t[at] && text[at - 1] === t[at - 1])) gain += 8;
    if (at === previous + 1) gain += 5;
    gain -= Math.min(3, (at - from) * 0.05);
    score += gain;
    positions.push(at);
    previous = at;
    from = at + 1;
  }
  return { score: score - text.length * 0.01, positions };
}

/** Filters and ranks `items` by `key(item)`; ties keep the original (recency) order. */
export function rank(items, query, key, limit = 200) {
  if (!query.trim()) return items.slice(0, limit).map((item) => ({ item, positions: [] }));
  const scored = [];
  items.forEach((item, index) => {
    const m = fuzzyMatch(query.trim(), key(item));
    if (m) scored.push({ item, positions: m.positions, score: m.score, index });
  });
  scored.sort((a, b) => b.score - a.score || a.index - b.index);
  return scored.slice(0, limit);
}

/** Splits text into `{ text, hit }` chunks for highlighting matched characters. */
export function highlight(text, positions) {
  const set = new Set(positions);
  const parts = [];
  for (let i = 0; i < text.length; i++) {
    const hit = set.has(i);
    const last = parts[parts.length - 1];
    if (last && last.hit === hit) last.text += text[i];
    else parts.push({ text: text[i], hit });
  }
  return parts;
}
