// settings.json → validated settings and the CSS variables they control.

// Powerline/devicon glyphs live in the Private Use Area; listing the common Nerd Font families
// after the main font lets the browser fall back per glyph so prompts render their icons.
export const NERD_FALLBACK = '"Symbols Nerd Font Mono", "Symbols Nerd Font", "FiraCode Nerd Font Mono", "JetBrainsMono Nerd Font Mono", "MesloLGS NF", "Hack Nerd Font Mono"';

/** Glob-lite matcher for explorer.exclude: exact names, "*.ext", "prefix*" and "*part*". */
export function excludeMatcher(patterns) {
  const tests = patterns.map((p) => {
    const escaped = p.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*").replace(/\?/g, ".");
    return new RegExp(`^${escaped}$`);
  });
  return (name) => tests.some((t) => t.test(name));
}

export const DEFAULT_SETTINGS = {
  theme: null,
  "ui.fontSize": 13,
  "ui.fontFamily": null,
  "terminal.fontSize": 14,
  "terminal.fontFamily": null,
  "terminal.lineHeight": 1.25,
  "editor.fontSize": 14,
  "editor.fontFamily": null,
  "editor.wordWrap": false,
  "editor.vim": false,
  "editor.tabSize": 4,
  "explorer.showHidden": true,
  "explorer.exclude": [],
};

const RANGES = { "ui.fontSize": [9, 24], "terminal.fontSize": [8, 32], "terminal.lineHeight": [1, 2], "editor.fontSize": [8, 32], "editor.tabSize": [1, 8] };

/** Parses settings text (JSON with optional comments already stripped server-side is not assumed). */
export function parseSettings(text) {
  if (!text) return { ...DEFAULT_SETTINGS };
  const raw = JSON.parse(stripComments(text));
  const out = { ...DEFAULT_SETTINGS };
  for (const [key, fallback] of Object.entries(DEFAULT_SETTINGS)) {
    const value = raw[key];
    if (value === undefined) continue;
    if (RANGES[key]) {
      const [min, max] = RANGES[key];
      if (typeof value === "number" && value >= min && value <= max) out[key] = value;
    } else if (typeof fallback === "boolean") {
      if (typeof value === "boolean") out[key] = value;
    } else if (Array.isArray(fallback)) {
      if (Array.isArray(value)) out[key] = value.filter((v) => typeof v === "string" && v).slice(0, 200);
    } else if (typeof value === "string" || value === null) {
      out[key] = value;
    }
  }
  return out;
}

/** Removes // and /* *\/ comments and trailing commas outside strings (settings.json is JSONC). */
export function stripComments(text) {
  let out = "";
  for (let i = 0, inString = false; i < text.length; i++) {
    const c = text[i];
    if (inString) {
      out += c;
      if (c === "\\") out += text[++i] ?? "";
      else if (c === '"') inString = false;
    } else if (c === '"') {
      inString = true;
      out += c;
    } else if (c === "/" && text[i + 1] === "/") {
      while (i < text.length && text[i] !== "\n") i++;
      out += "\n";
    } else if (c === "/" && text[i + 1] === "*") {
      i = text.indexOf("*/", i + 2);
      if (i < 0) break;
      i++;
    } else {
      out += c;
    }
  }
  return out.replace(/,(\s*[}\]])/g, "$1");
}

export function applySettings(settings, root = document.documentElement) {
  const set = (name, value) => (value == null ? root.style.removeProperty(name) : root.style.setProperty(name, value));
  set("--font-size-ui", `${settings["ui.fontSize"]}px`);
  set("--term-font-size", `${settings["terminal.fontSize"]}px`);
  set("--term-line-height", String(settings["terminal.lineHeight"]));
  set("--editor-font-size", `${settings["editor.fontSize"]}px`);
  const family = (name, fallback) => (name ? `"${name.replace(/"/g, "")}", ${fallback}` : null);
  set("--font-ui", family(settings["ui.fontFamily"], "system-ui, sans-serif"));
  set("--font-mono", family(settings["terminal.fontFamily"], `${NERD_FALLBACK}, monospace`));
  set("--font-editor", family(settings["editor.fontFamily"], `${NERD_FALLBACK}, monospace`));
}
