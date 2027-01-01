// @vitest-environment happy-dom
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it, vi } from "vitest";
import { ICONS, KIT_GLYPHS, SAME_DRAWING, svgIcon } from "@/icons/catalog.js";

const APP = join(import.meta.dirname, "..", "..");
const ROOT = join(APP, "..");
const TABLER = join(APP, "node_modules", "@tabler", "icons", "icons", "outline");
const BACKGROUND = "M0 0h24v24H0z";

// The names of PATHS in Icon.svelte today, without command, editor, history and share.
const TODAY_NAMES = [
  "winMinimize", "winMaximize", "winRestore", "monitor", "files", "search", "agents", "plus",
  "collapse", "eye", "eyeOff", "branch", "pull", "push", "refresh", "external", "close", "qr",
  "pencil", "eraser", "trash", "undo", "redo", "blocks", "select", "float", "dock", "more", "chat",
  "paperclip", "save", "stage", "unstage", "discard", "chevronDown", "panel", "settings",
  "splitDown", "maximize", "minimize", "wrap", "terminal", "server", "user", "home", "chevronLeft",
  "chevronRight", "up", "down", "split", "lines", "code", "globe", "folder", "sparkles", "archive",
  "archiveRestore", "swap", "compare",
];

function pathTags(svg) {
  return [...svg.matchAll(/<path\b[^>]*>/g)].map((match) => match[0]);
}

function pathD(tag) {
  return tag.match(/\bd="([^"]*)"/)?.[1] ?? tag.match(/\bd='([^']*)'/)?.[1] ?? "";
}

function drawingPaths(svg) {
  return pathTags(svg).filter((tag) => pathD(tag).trim() !== BACKGROUND);
}

function sourceFiles(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return sourceFiles(path);
    return /\.(svelte|js)$/.test(name) && !/\.test\.(js|svelte)$/.test(name) ? [path] : [];
  });
}

const lineOf = (text, index) => text.slice(0, index).split("\n").length;
const relative = (file) => file.slice(ROOT.length + 1);
// Files whose `icon:` is the name of an icon; elsewhere it can be a url or an element.
const WITH_ICON_KEYS = /^(app\/src\/(App|layout\/PanelControls|chat\/ChatPanel)\.svelte|app\/src\/terminal\/touch\.js|app\/src\/palette\/.*|plugins\/.*)$/;

const SOURCES = [join(APP, "src"), join(ROOT, "plugins")].flatMap(sourceFiles).map((file) => ({ file: relative(file), text: readFileSync(file, "utf8") }));

/** The texts that an expression can give: not the keys of a property, compared values or arguments. */
function literals(expression) {
  const rest = expression
    .replace(/\[\s*(["'])[^"']*\1\s*\]/g, "")
    .replace(/[!=]==?\s*(["'])[^"']*\1/g, "")
    .replace(/\w+\([^()]*(\)|$)/g, "");
  return [...rest.matchAll(/(["'])([^"']*)\1/g)].map((match) => match[2]);
}

/** Icon names written in a source, each with its line; `kit`: a name of KIT_GLYPHS. */
function namesIn(text, { keys = false } = {}) {
  const found = [];
  const add = (pattern, kit = false) => {
    for (const match of text.matchAll(pattern)) {
      const names = match[1] === undefined ? literals(match[2] ?? "") : [match[1]];
      found.push(...names.map((name) => ({ name, kit, line: lineOf(text, match.index) })));
    }
  };
  add(/<Icon\b[^<]*?\bname=(?:"([^"]*)"|\{((?:\{[^}]*\}|[^{}])*)\})/g);
  add(/\biconName=(?:"([^"]*)"|\{([^}]*)\})/g);
  add(/\bsvgIcon\("([^"]*)"/g);
  add(/\bglyph\((?:"([^"]*)"|([^,)]*))/g, true);
  if (keys) {
    add(/\bicon:(?:\s*"([^"]*)"|([^,}\n]*))/g);
    add(/\bglyph:(?:\s*"([^"]*)"|([^,}\n]*))/g, true);
  }
  return found;
}

describe("icon catalog", () => {
  it("keeps every name used today and removes command, editor and history", () => {
    for (const name of TODAY_NAMES) expect(ICONS, name).toHaveProperty(name);
    for (const name of ["command", "editor", "history"]) expect(ICONS, name).not.toHaveProperty(name);
  });

  it("stores an outline drawing without the 24x24 background", () => {
    for (const [name, icon] of Object.entries(ICONS)) {
      expect(typeof icon.tabler, name).toBe("string");
      expect(icon.tabler, name).not.toBe("");
      expect(typeof icon.d, name).toBe("string");
      expect(icon.d.length, name).toBeGreaterThan(0);
      expect(icon.d.startsWith("M"), name).toBe(true);
      expect(icon.d, name).not.toContain(BACKGROUND);
    }
  });

  it("takes every drawing verbatim from its Tabler outline file", () => {
    for (const [name, icon] of Object.entries(ICONS)) {
      const svg = readFileSync(join(TABLER, `${icon.tabler}.svg`), "utf8");
      const paths = drawingPaths(svg);
      expect(paths.map(pathD).join(""), name).toBe(icon.d);
      for (const tag of paths) expect(tag, `${name}: ${tag}`).not.toMatch(/\b(?:fill|opacity)\s*=/);
    }
  });

  it("lists every shared drawing with a reason and no invented pair", () => {
    const byDrawing = new Map();
    for (const [name, icon] of Object.entries(ICONS)) {
      const names = byDrawing.get(icon.d) ?? [];
      names.push(name);
      byDrawing.set(icon.d, names);
    }
    const groups = [...byDrawing.values()]
      .filter((names) => names.length > 1)
      .map((names) => [...names].sort())
      .sort((a, b) => a.join("\0").localeCompare(b.join("\0")));
    const entries = new Map();
    for (const entry of SAME_DRAWING) {
      expect(Array.isArray(entry.names), JSON.stringify(entry)).toBe(true);
      expect(entry.names.length, JSON.stringify(entry)).toBeGreaterThanOrEqual(2);
      expect(new Set(entry.names).size, JSON.stringify(entry)).toBe(entry.names.length);
      expect(typeof entry.why, JSON.stringify(entry)).toBe("string");
      expect(entry.why.trim().length, JSON.stringify(entry)).toBeGreaterThan(0);
      const drawings = new Set();
      for (const name of entry.names) {
        expect(ICONS, name).toHaveProperty(name);
        drawings.add(ICONS[name].d);
      }
      expect(drawings.size, JSON.stringify(entry)).toBe(1);
      const names = [...entry.names].sort();
      entries.set(names.join("\0"), names);
    }
    expect(entries.size).toBe(SAME_DRAWING.length);
    const listed = [...entries.values()].sort((a, b) => a.join("\0").localeCompare(b.join("\0")));
    expect(listed).toEqual(groups);
  });

  it("finds the names written in a source and nothing else", () => {
    const names = (text, options) => namesIn(text, options).map((one) => one.name);
    expect(names('<Icon name="nope"/>')).toEqual(["nope"]);
    expect(names('<Icon size={12} name={a ? "x1" : "x2"} />')).toEqual(["x1", "x2"]);
    expect(names('<Icon name={{ a: "x1", b: "x2" }[kind]} />')).toEqual(["x1", "x2"]);
    expect(names('<PanelFrame iconName="nope" />')).toEqual(["nope"]);
    expect(names('{ label: t("x"), icon: on ? "x1" : "x2", run }', { keys: true })).toEqual(["x1", "x2"]);
    expect(names('{ icon: icon("docker", 16) }', { keys: true })).toEqual([]);
    expect(names('<Icon name={f(a) ? "x1" : "x2"} />')).toEqual(["x1", "x2"]);
    expect(names('glyph(open ? "x1" : "x2", 12); svgIcon("x3", 14)')).toEqual(["x3", "x1", "x2"]);
    expect(names('{ glyph: on ? "x1" : "x2" }', { keys: true })).toEqual(["x1", "x2"]);
    expect(namesIn('\n\nglyph("nope", 12)')).toEqual([{ name: "nope", kit: true, line: 3 }]);
    expect(names('<Icon name={settings["explorer.showHidden"] ? "eye" : "eyeOff"} />')).toEqual(["eye", "eyeOff"]);
    expect(names('<Icon name={kind === "file" ? "eye" : "eyeOff"} />')).toEqual(["eye", "eyeOff"]);
  });

  it("knows every name that the sources write", () => {
    const unknown = SOURCES.flatMap(({ file, text }) =>
      namesIn(text, { keys: WITH_ICON_KEYS.test(file) })
        .filter(({ name }) => !/^[A-Z]$/.test(name)) // The letter of a Space.
        .filter(({ name, kit }) => !Object.hasOwn(kit ? KIT_GLYPHS : ICONS, name))
        .map(({ name, line }) => `${file}:${line} ${name}`),
    );
    expect(unknown).toEqual([]);
  });

  it("reads the name of every Icon", () => {
    const pattern = /<Icon\b[^<]*?\bname=(?:"[^"]*"|\{(?:\{[^}]*\}|[^{}])*\})/g;
    for (const { file, text } of SOURCES) expect([...text.matchAll(pattern)].length, file).toBe([...text.matchAll(/<Icon\b/g)].length);
  });

  it("has the only drawings of the interface", () => {
    const drawn = SOURCES.filter(({ file, text }) => file !== "app/src/icons/catalog.js" && /["'`]M ?-?[\d.]+[ ,-]/.test(text));
    expect(drawn.map(({ file }) => file)).toEqual([]);
  });
});

describe("svgIcon", () => {
  it("builds an accessible 24-unit stroke icon of the requested size", () => {
    const svg = svgIcon("branch", 14);
    expect(svg.tagName.toLowerCase()).toBe("svg");
    expect(svg.classList.contains("icon")).toBe(true);
    expect(svg.getAttribute("viewBox")).toBe("0 0 24 24");
    expect(svg.getAttribute("stroke-width")).toBe("1.8");
    expect(svg.getAttribute("stroke-linecap")).toBe("round");
    expect(svg.getAttribute("stroke-linejoin")).toBe("round");
    expect(svg.getAttribute("stroke")).toBe("currentColor");
    expect(svg.getAttribute("fill")).toBe("none");
    expect(svg.getAttribute("width")).toBe("14");
    expect(svg.getAttribute("height")).toBe("14");
    expect(svg.getAttribute("aria-hidden")).toBe("true");
    expect(svg.querySelector("path")?.getAttribute("d")).toBe(ICONS.branch.d);
    expect(svgIcon("branch").getAttribute("width")).toBe("16");
  });

  it("warns and returns an empty svg for an unknown name", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    try {
      const svg = svgIcon("nope");
      expect(svg.tagName.toLowerCase()).toBe("svg");
      expect(svg.querySelector("path")?.getAttribute("d") ?? "").toBe("");
      expect(warn).toHaveBeenCalled();
    } finally {
      warn.mockRestore();
    }
  });
});
