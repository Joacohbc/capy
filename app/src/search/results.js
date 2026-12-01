// Flattens streamed search results into virtualizable rows.

export function flattenResults(files, collapsed) {
  const rows = [];
  for (const file of files) {
    const open = !collapsed.has(file.path);
    rows.push({ kind: "file", key: file.path, file, open });
    if (!open) continue;
    for (const m of file.matches) rows.push({ kind: "match", key: `${file.path}:${m.line}`, file, match: m });
  }
  return rows;
}

/** Splits a line into `{ text, hit }` segments using UTF-16 ranges. */
export function segments(text, ranges) {
  const out = [];
  let at = 0;
  for (const [start, end] of ranges) {
    if (start < at) continue;
    if (start > at) out.push({ text: text.slice(at, start), hit: false });
    out.push({ text: text.slice(start, end), hit: true });
    at = end;
  }
  if (at < text.length) out.push({ text: text.slice(at), hit: false });
  return out;
}
