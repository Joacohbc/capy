// Copies Material Icon Theme SVGs into public/icons and writes a compact manifest that resolves
// names exactly like the VS Code extension (file name → longest extension → language id).
import { cpSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const app = join(dirname(fileURLToPath(import.meta.url)), "..");
const pkg = join(app, "node_modules", "material-icon-theme");
const tabler = join(app, "node_modules", "@tabler", "icons");
const out = process.argv[2] ? resolve(process.argv[2]) : join(app, "public", "icons");
const theme = JSON.parse(readFileSync(join(pkg, "dist", "material-icons.json"), "utf8"));

// VS Code's built-in extension → language id associations for languages the theme maps by id.
const LANGUAGE_BY_EXTENSION = {
  rs: "rust", py: "python", pyi: "python", go: "go", js: "javascript", mjs: "javascript", cjs: "javascript",
  ts: "typescript", mts: "typescript", cts: "typescript", jsx: "javascriptreact", tsx: "typescriptreact",
  json: "json", jsonc: "jsonc", md: "markdown", markdown: "markdown", html: "html", htm: "html", css: "css",
  scss: "scss", less: "less", sh: "shellscript", bash: "shellscript", zsh: "shellscript", yml: "yaml", yaml: "yaml",
  c: "c", h: "c", cpp: "cpp", cc: "cpp", cxx: "cpp", hpp: "cpp", java: "java", kt: "kotlin", rb: "ruby",
  php: "php", sql: "sql", xml: "xml", svelte: "svelte", vue: "vue", lua: "lua", swift: "swift", cs: "csharp",
  dart: "dart", r: "r", pl: "perl", ps1: "powershell", bat: "bat", ini: "ini", dockerfile: "dockerfile",
  makefile: "makefile", mk: "makefile", groovy: "groovy", fs: "fsharp", clj: "clojure", ex: "elixir",
  exs: "elixir", erl: "erlang", hs: "haskell", jl: "julia", scala: "scala", tex: "latex", txt: "plaintext",
  diff: "diff", patch: "diff", gitignore: "ignore", toml: "toml", graphql: "graphql", proto: "proto3",
};

const iconFile = (id) => theme.iconDefinitions[id]?.iconPath.split("/").pop().replace(/\.svg$/, "");
const translate = (map) => Object.fromEntries(Object.entries(map ?? {}).map(([k, id]) => [k.toLowerCase(), iconFile(id)]).filter(([, v]) => v));

const fileExtensions = translate(theme.fileExtensions);
for (const [ext, lang] of Object.entries(LANGUAGE_BY_EXTENSION)) {
  const id = theme.languageIds[lang];
  if (id && !fileExtensions[ext]) fileExtensions[ext] = iconFile(id);
}

// capy's notes have no Material icon.
fileExtensions.carpi = "capynote";
fileExtensions.capynote = "capynote";

const manifest = {
  file: iconFile(theme.file),
  folder: iconFile(theme.folder),
  folderExpanded: iconFile(theme.folderExpanded),
  rootFolder: iconFile(theme.rootFolder),
  rootFolderExpanded: iconFile(theme.rootFolderExpanded),
  fileNames: translate(theme.fileNames),
  fileExtensions,
  folderNames: translate(theme.folderNames),
  folderNamesExpanded: translate(theme.folderNamesExpanded),
  light: {
    fileNames: translate(theme.light?.fileNames),
    fileExtensions: translate(theme.light?.fileExtensions),
    folderNames: translate(theme.light?.folderNames),
    folderNamesExpanded: translate(theme.light?.folderNamesExpanded),
  },
};

// capy's own icons (brands the theme lacks, e.g. Antigravity) live tracked in public/icons and win
// on name clashes, so the folder is refreshed around them instead of being wiped.
const OWN = new Set(["antigravity.svg", "capynote.svg"]);
mkdirSync(out, { recursive: true });
for (const name of readdirSync(out)) if (!OWN.has(name)) rmSync(join(out, name), { recursive: true, force: true });
cpSync(join(pkg, "icons"), out, { recursive: true, filter: (src) => !OWN.has(basename(src)) });
writeFileSync(join(out, "manifest.json"), JSON.stringify(manifest));
cpSync(join(pkg, "LICENSE"), join(out, "LICENSE"));
cpSync(join(tabler, "LICENSE"), join(out, "TABLER-LICENSE"));
console.log(`icons: ${Object.keys(theme.iconDefinitions).length} svgs, manifest ${(JSON.stringify(manifest).length / 1024).toFixed(0)} KB`);
