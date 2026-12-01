// RFC 4180 parsing with hard caps, so a huge file cannot blow up memory.

export const MAX_ROWS = 5000;
export const MAX_COLS = 60;

export function parseDelimited(text, delimiter, maxRows = MAX_ROWS, maxCols = MAX_COLS) {
  const rows = [];
  let row = [];
  let field = "";
  let quoted = false;
  let widest = 0;
  let truncated = false;
  const endField = () => {
    if (row.length < maxCols) row.push(field);
    else truncated = true;
    field = "";
  };
  const endRow = () => {
    endField();
    widest = Math.max(widest, row.length);
    rows.push(row);
    row = [];
  };
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (quoted) {
      if (ch === '"') {
        if (text[i + 1] === '"') { field += '"'; i++; }
        else quoted = false;
      } else field += ch;
      continue;
    }
    if (ch === '"' && field === "") quoted = true;
    else if (ch === delimiter) endField();
    else if (ch === "\n" || ch === "\r") {
      if (ch === "\r" && text[i + 1] === "\n") i++;
      endRow();
      if (rows.length >= maxRows) { truncated = i < text.length - 1; break; }
    } else field += ch;
  }
  if (rows.length < maxRows && (field !== "" || row.length)) endRow();
  return { rows, columns: widest, truncated };
}

/** Tab for .tsv; otherwise the most frequent of `,` `;` `\t` in the first line. */
export function detectDelimiter(text, path = "") {
  if (path.toLowerCase().endsWith(".tsv")) return "\t";
  const first = text.slice(0, text.indexOf("\n") >>> 0 || 4096);
  let best = ",";
  let bestCount = 0;
  for (const d of [",", ";", "\t", "|"]) {
    const count = first.split(d).length - 1;
    if (count > bestCount) { best = d; bestCount = count; }
  }
  return best;
}

/** Column widths in px from content length, sampling the first rows. */
export function columnWidths(rows, columns, sample = 200) {
  const widths = Array(columns).fill(4);
  for (const row of rows.slice(0, sample)) row.forEach((cell, i) => { widths[i] = Math.max(widths[i], Math.min(cell.length, 40)); });
  return widths.map((chars) => Math.round(chars * 7.5 + 20));
}
