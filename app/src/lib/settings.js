// settings.json → validated settings and the CSS variables they control.

import { t } from "@/lib/i18n.js";
import { DEFAULT_WEB_PANELS } from "@/browser/webPanels.js";

// Powerline/devicon glyphs live in the Private Use Area; listing the common Nerd Font families
// after the main font lets the browser fall back per glyph so prompts render their icons.
/** Fonts shipped inside capy (assets/fonts); pickers list them even when they are not installed. */
export const BUNDLED_FONTS = ["MonaspiceAr Nerd Font Mono", "MonaspiceKr Nerd Font Mono", "MonaspiceNe Nerd Font Mono", "MonaspiceRn Nerd Font Mono", "MonaspiceXe Nerd Font Mono", "FiraCode Nerd Font Mono"];

export const withBundledFonts = (installed) => [...BUNDLED_FONTS, ...installed.filter((f) => !BUNDLED_FONTS.includes(f))];

export const NERD_FALLBACK = '"FiraCode Nerd Font Mono", "Symbols Nerd Font Mono", "Symbols Nerd Font", "JetBrainsMono Nerd Font Mono", "MesloLGS NF", "Hack Nerd Font Mono"';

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
  "ui.language": null,
  "ui.appIcon": null,
  "updates.mode": null,
  "ui.fontSize": 13,
  "ui.fontFamily": null,
  "terminal.fontSize": 14,
  "terminal.fontFamily": null,
  "terminal.lineHeight": 1.25,
  "terminal.restoreScrollback": true,
  "editor.fontSize": 14,
  "editor.fontFamily": null,
  "editor.wordWrap": false,
  "editor.vim": false,
  "editor.tabSize": 4,
  "editor.gitGutter": true,
  "editor.bracketColors": true,
  "editor.indentColors": true,
  "markdown.tableCells": "wrap",
  "explorer.showHidden": true,
  "explorer.compactFolders": true,
  "explorer.exclude": [],
  "git.scanDepth": 3,
  "plugins.disabled": [],
  "memory.docs": null,
  "memory.docsFolder": null,
  "pets.enabled": false,
  "pets.size": 1,
  "web.access": null,
  "webPanels.list": DEFAULT_WEB_PANELS,
};

/** A folder of a repository, from its root. Rust also looks at its links. */
export const isFolderInside = (text) => text.trim() !== "" && !text.trim().startsWith("/") && !text.split("/").some((part) => ["..", ".", ".git"].includes(part.trim()));

const RANGES = { "ui.fontSize": [9, 24], "terminal.fontSize": [8, 32], "terminal.lineHeight": [1, 2], "editor.fontSize": [8, 32], "editor.tabSize": [1, 8], "git.scanDepth": [1, 8], "pets.size": [0.5, 3] };

/** Parses settings text (JSON with optional comments already stripped server-side is not assumed). */
/** Explicit values that name the default, read as null so the settings panel shows the default. */
const DEFAULT_NAMES = { "ui.appIcon": "peek" };

/** Strings that must be one of a list, or pass a check; anything else falls back to the default. */
const STRING_CHECKS = {
  "web.access": (v) => ["tailscale", "tailscale-ip", "cloudflare"].includes(v),
  "memory.docs": (v) => ["repo", "capy"].includes(v),
  "memory.docsFolder": isFolderInside,
  "markdown.tableCells": (v) => ["wrap", "truncate"].includes(v),
};

export function parseSettings(text) {
  if (!text) return { ...DEFAULT_SETTINGS };
  const raw = JSON.parse(stripComments(text));
  const out = { ...DEFAULT_SETTINGS };
  for (const [key, fallback] of Object.entries(DEFAULT_SETTINGS)) {
    const value = raw[key];
    if (value === undefined || value === DEFAULT_NAMES[key]) continue;
    if (RANGES[key]) {
      const [min, max] = RANGES[key];
      if (typeof value === "number" && value >= min && value <= max) out[key] = value;
    } else if (STRING_CHECKS[key]) {
      if (typeof value === "string" && STRING_CHECKS[key](value)) out[key] = value;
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
  set("--font-ui", family(settings["ui.fontFamily"], `"MonaspiceXe Nerd Font Mono", "Inter Variable", system-ui, sans-serif`));
  set("--font-mono", family(settings["terminal.fontFamily"], `${NERD_FALLBACK}, monospace`));
  set("--font-editor", family(settings["editor.fontFamily"], `${NERD_FALLBACK}, monospace`));
}

/**
 * Describes every setting for the visual settings panel; settings.json stays the source of truth.
 * Types: number (min/max/step), boolean, font (mono → monospace list), theme, list (strings), text (one string, placeholder, optional validate(value) → bool),
 * choice (options: [{value, label}], "" = null), webPanels (editor of saved web panels).
 */
/** Built on demand so the labels use the language chosen at startup. */
export const settingsSchema = () => [
  { section: t("Apariencia"), key: "ui.language", label: t("Idioma"), type: "choice", options: [{ value: "", label: t("Sistema") }, { value: "es", label: "Español" }, { value: "en", label: "English" }], description: t("Idioma de la interfaz. Al cambiarlo la ventana se recarga; las terminales siguen abiertas.") },
  { section: t("Actualizaciones"), key: "updates.mode", label: t("Actualizaciones"), type: "choice", options: [{ value: "", label: t("Automáticas") }, { value: "notify", label: t("Solo avisar") }, { value: "off", label: t("Desactivadas") }], description: t("Busca un release nuevo al abrir y cada 6 horas. Automáticas lo instala solo y se aplica al reiniciar capy (botón en la barra de estado); las terminales siguen abiertas.") },
  { section: t("Apariencia"), key: "ui.appIcon", label: t("Ícono de la app"), type: "choice", options: [{ value: "", label: t("Asoma") }, { value: "onsen", label: "Onsen" }, { value: "yuzu", label: "Yuzu" }], description: t("Ícono de la ventana y, si capy se instaló con install.sh, del menú y el panel del escritorio.") },
  { section: t("Apariencia"), key: "theme", label: t("Tema de color"), type: "theme", description: t("Temas de VS Code instalados o JSON en ~/.config/capy/themes. Colorea la terminal, el código y git; la interfaz mantiene la paleta neutra de capy.") },
  { section: t("Apariencia"), key: "ui.fontFamily", label: t("Fuente de la interfaz"), type: "font", mono: false, description: t("Vacío usa MonaspiceXe (Monaspace Xenon), incluida en capy.") },
  { section: t("Apariencia"), key: "ui.fontSize", label: t("Tamaño de la interfaz"), type: "number", min: 9, max: 24, step: 1, unit: "px" },
  { section: "Terminal", key: "terminal.fontFamily", label: t("Fuente"), type: "font", mono: true, description: t("Vacío usa MonaspiceRn (Monaspace Radon), incluida en capy. FiraCode Nerd Font Mono queda siempre como respaldo para los íconos del prompt.") },
  { section: "Terminal", key: "terminal.fontSize", label: t("Tamaño de fuente"), type: "number", min: 8, max: 32, step: 1, unit: "px" },
  { section: "Terminal", key: "terminal.lineHeight", label: t("Alto de línea"), type: "number", min: 1, max: 2, step: 0.05 },
  { section: "Terminal", key: "terminal.restoreScrollback", label: t("Restaurar salida anterior"), type: "boolean", description: t("Muestra la última salida guardada en ~/.local/state/capy/terminals/ al reabrir una terminal después de reiniciar.") },
  { section: "Editor", key: "editor.fontFamily", label: t("Fuente"), type: "font", mono: true, description: t("Vacío usa MonaspiceKr (Monaspace Krypton), incluida en capy.") },
  { section: "Editor", key: "editor.fontSize", label: t("Tamaño de fuente"), type: "number", min: 8, max: 32, step: 1, unit: "px" },
  { section: "Editor", key: "editor.tabSize", label: t("Ancho de tabulación"), type: "number", min: 1, max: 8, step: 1 },
  { section: "Editor", key: "editor.wordWrap", label: t("Ajuste de línea"), type: "boolean" },
  { section: "Editor", key: "editor.vim", label: t("Modo vim"), type: "boolean" },
  { section: "Editor", key: "editor.gitGutter", label: t("Cambios de git en el margen"), type: "boolean", description: t("Marcas en el margen del editor para las líneas nuevas, modificadas o eliminadas respecto del index de git.") },
  { section: "Editor", key: "editor.bracketColors", label: t("Colorear corchetes"), type: "boolean", description: t("Colorea (), [] y {} según su nivel de anidamiento.") },
  { section: "Editor", key: "editor.indentColors", label: t("Colorear la indentación"), type: "boolean", description: t("Fondo de un color distinto para cada nivel de sangría.") },
  { section: t("Visor Markdown"), key: "markdown.tableCells", label: t("Celdas de tablas"), type: "choice", options: [{ value: "wrap", label: t("Ajustar texto") }, { value: "truncate", label: t("Cortar") }], description: t("Cómo se muestran las celdas de las tablas en el visor Markdown: en varias líneas o cortadas en una sola línea con «…». Cada tabla puede cambiarlo desde su botón.") },
  { section: t("Explorador"), key: "explorer.compactFolders", label: t("Compactar carpetas"), type: "boolean", description: t("Une en una sola fila las carpetas cuyo único contenido es otra carpeta, como src/main/java/com.") },
  { section: t("Explorador"), key: "explorer.showHidden", label: t("Mostrar archivos ocultos"), type: "boolean", description: t("Archivos y carpetas que empiezan con «.».") },
  { section: "Plugins", key: "plugins.disabled", label: t("Plugins desactivados"), type: "list", description: t("Ids de plugins a no cargar: system-monitor, ports-monitor, docker-monitor, ai-usage, pets. Se aplica al reiniciar.") },
  { section: t("Memoria de los espacios"), key: "memory.docs", label: t("Documentación de los proyectos"), type: "choice", options: [{ value: "", label: t("Automático") }, { value: "repo", label: t("En el repositorio") }, { value: "capy", label: t("En capy") }], description: t("Dónde guardan los agentes lo que conviene saber de un proyecto. Automático: en el repositorio si ya tiene esa carpeta, y si no en capy. Cada proyecto puede elegir otra cosa en el panel Memoria.") },
  { section: t("Memoria de los espacios"), key: "memory.docsFolder", label: t("Carpeta de la documentación"), type: "text", placeholder: ".docs", validate: isFolderInside, description: t("Desde la raíz de cada repositorio. Vacío usa .docs.") },
  { section: t("Mascotas"), key: "pets.enabled", label: t("Mostrar mascotas"), type: "boolean", description: t("Mascotas que pasean sobre los paneles. Agrégalas desde la paleta («Mascotas: agregar…»), arrástralas o lánzalas con el mouse y haz clic para que salten. Animan a 30 fps mientras se mueven y nunca con la ventana oculta.") },
  { section: t("Mascotas"), key: "pets.size", label: t("Tamaño de las mascotas"), type: "number", min: 0.5, max: 3, step: 0.25, unit: "×", description: t("Multiplica el tamaño de las mascotas y de los tiles; se aplica al instante.") },
  { section: t("Explorador"), key: "explorer.exclude", label: t("Excluir"), type: "list", description: t("Nombres o patrones: node_modules, *.pyc, build*.") },
  { section: "capy-web", key: "web.access", label: t("Acceso desde otro equipo"), type: "choice", options: [{ value: "", label: t("Local (túnel SSH)") }, { value: "tailscale", label: "Tailscale (HTTPS)" }, { value: "tailscale-ip", label: t("Tailscale (IP)") }, { value: "cloudflare", label: "Cloudflare Tunnel" }], description: t("Cómo se abre capy-web desde otro equipo. Se usa al iniciarlo desde el globo de la barra; también se cambia en ese diálogo.") },
  { section: t("Paneles web"), key: "webPanels.list", label: t("Paneles web"), type: "webPanels", description: t("Páginas que se abren desde la paleta («Panel web: …»), con la dirección que quieras.") },
  { section: "Git", key: "git.scanDepth", label: t("Profundidad al buscar repositorios"), type: "number", min: 1, max: 8, step: 1, description: t("Niveles de subcarpetas que se recorren al buscar repositorios git desde el panel de Cambios.") },
];

export function matchesQuery(item, query) {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return [item.section, item.key, item.label, item.description ?? ""].some((t) => t.toLowerCase().includes(q));
}
