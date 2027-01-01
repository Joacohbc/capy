// The document of a board's live part (D69): the agent's HTML as it is, after capy's look, runtime
// and components. It is only joined as text: reading it here would let a few kilobytes of nested
// tags take the memory of capy's window. The engine applies the policy whatever the HTML says
// (`capy_core::control::board::CSP`), and refuses to go anywhere else.

import runtime from "@/boards/runtime.js?raw";
import frameBridge from "@/boards/frameBridge.js?raw";
import look from "@/boards/board.css?raw";
import { t } from "@/lib/i18n.js";

const sources = import.meta.glob("@/boards/components/*.js", { query: "?raw", import: "default", eager: true });

/** Each component from its own file: the tag and description of its first line, and the example of the second. */
export const COMPONENTS = Object.values(sources).map((source) => {
  const [first, second] = source.split("\n");
  const [, tag, description] = first.match(/^\/\/ (capy-[a-z]+): (.+)$/);
  return { tag, description, example: second.replace(/^\/\/ /, ""), source };
}).sort((a, b) => a.tag.localeCompare(b.tag));

/** What `board-components` answers. */
export const componentsText = () =>
  [
    "HTML elements ready to use in a board, with capy's look. Plain HTML has it too, and these CSS variables follow the theme: --bg-app --bg-card --bg-raised --line --fg --fg-muted --accent --accent-fg --success --warning --danger --font-ui --font-mono. A board has no network, sound, video nor WebGL.",
    ...COMPONENTS.map(({ tag, description, example }) => `${tag}: ${description}\n  ${example}`),
  ].join("\n\n");

export const BOARD_CSP = "default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval' blob: data:; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; worker-src blob: data:; connect-src data: blob:; form-action 'none'; base-uri 'none'";

const TOKENS = ["--bg-app", "--bg-card", "--bg-raised", "--bg-hover", "--bg-selected", "--line", "--line-focus", "--fg", "--fg-muted", "--accent", "--accent-fg", "--danger", "--warning", "--success", "--radius-card", "--radius-ctl", "--radius-chip", "--ease", "--font-ui", "--font-mono"];

/** The tokens of capy's theme now, as the CSS of a board. */
export function themeCss(root = document.documentElement) {
  const style = getComputedStyle(root);
  const scheme = root.dataset.light === "1" ? "light" : "dark";
  return `:root{color-scheme:${scheme};${TOKENS.map((name) => `${name}:${style.getPropertyValue(name).trim()}`).join(";")}}`;
}

const USES_MONO = /<(?:pre|code|kbd|capy-code|capy-file)\b|--font-mono/i;

/** The families a board can use. When they change, a running board needs its faces again. */
export const fontFamilies = (root = document.documentElement) => ["--font-ui", "--font-mono"].map((name) => getComputedStyle(root).getPropertyValue(name).split(",")[0].trim().replaceAll('"', ""));

/** The faces of capy's fonts that a board uses, as `{ family, weight, path }`. It can load nothing: `board.rs` puts their data inside. */
export function fontFaces(html = "--font-mono", root = document.documentElement) {
  const [ui, mono] = fontFamilies(root);
  const wanted = [[ui, ["400", "700"]], ...(USES_MONO.test(html) ? [[mono, ["400"]]] : [])];
  const rules = [...document.styleSheets].flatMap((sheet) => [...sheet.cssRules]).filter((rule) => rule.type === CSSRule.FONT_FACE_RULE);
  const faces = rules.flatMap(({ style, parentStyleSheet }) => {
    const [family, weight] = [style.getPropertyValue("font-family").replaceAll('"', ""), style.getPropertyValue("font-weight")];
    if (!wanted.some(([name, weights]) => name === family && weights.includes(weight))) return [];
    const [, address] = style.getPropertyValue("src").match(/url\("?([^")]+)"?\)/);
    return [{ family, weight, path: new URL(address, parentStyleSheet.href ?? document.baseURI).pathname }];
  });
  return faces;
}

/** Where the data of the fonts goes: here, or in `board.rs`. */
export const FONTS_SLOT = '<style id="capy-fonts"></style>';

/** `isFramed`: for a frame of a browser, which has no other world for the bridge. */
export function boardDocument(html, { theme = "", title = "", isFramed = false } = {}) {
  const source = String(html ?? "");
  const labels = JSON.stringify({ previous: t("Anterior"), next: t("Siguiente"), filter: t("Filtrar"), recommended: t("Recomendada") });
  const hasLang = /<html\b[^>]*\blang=/i.test(source.slice(0, 2000));
  const text = (value) => value.replaceAll("&", "&amp;").replaceAll("<", "&lt;");
  const head = [
    `<!doctype html><html${hasLang ? "" : ` lang="${document.documentElement.lang}"`}><head>`,
    `<meta http-equiv="Content-Security-Policy" content="${BOARD_CSP}"><meta charset="utf-8"><title>${text(title)}</title>`,
    `${FONTS_SLOT}<style id="capy-theme">${theme.replaceAll("<", "")}</style><style>${look}</style>`,
    ...(isFramed ? [`<script>${frameBridge}</script>`] : []),
    `<script>${runtime.replace("/* capy:text */ {}", () => labels)}</script>`,
    // When everything is read, so each component finds its children, and before the modules of the board.
    `<script>document.addEventListener("readystatechange", () => {${COMPONENTS.map((one) => `{${one.source}}`).join("\n")}}, { once: true });</script>`,
    "",
  ].join("\n");
  return head.replace("0 /* capy:before */", String(head.split("\n").length - 1)) + source;
}
