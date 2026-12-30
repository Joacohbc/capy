// The document of a board's live part (D69): the agent's HTML, rebuilt through an inert parse like
// the HTML preview (D46), with capy's look, runtime and components around it. The engine applies
// the same policy again whatever this says (`capy_core::control::board::CSP`).

import runtime from "@/boards/runtime.js?raw";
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
    "HTML elements ready to use in a board, with capy's look. Plain HTML has it too, and these CSS variables follow the theme: --bg-app --bg-card --bg-raised --line --fg --fg-muted --accent --accent-fg --success --warning --danger --font-ui --font-mono.",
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

/** The faces of capy's fonts that a board uses, as CSS with their data inside: it can load nothing. */
export async function fontCss(html, root = document.documentElement) {
  const style = getComputedStyle(root);
  const families = [["--font-ui", ["400", "700"]], ...(USES_MONO.test(html) ? [["--font-mono", ["400"]]] : [])].map(([name, weights]) => [style.getPropertyValue(name).split(",")[0].trim().replaceAll('"', ""), weights]);
  const rules = [...document.styleSheets].flatMap((sheet) => [...sheet.cssRules]).filter((rule) => rule.type === CSSRule.FONT_FACE_RULE);
  const faces = families.flatMap(([family, weights]) => rules.filter(({ style: face }) => face.getPropertyValue("font-family").replaceAll('"', "") === family && weights.includes(face.getPropertyValue("font-weight"))));
  return (await Promise.all([...new Set(faces)].map(withData))).join("");
}

async function withData(face) {
  const source = face.style.getPropertyValue("src");
  const [whole, address] = source.match(/url\("?([^")]+)"?\)/);
  const blob = await (await fetch(new URL(address, face.parentStyleSheet.href ?? document.baseURI))).blob();
  const data = await new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
  const of = (name) => face.style.getPropertyValue(name);
  return `@font-face{font-family:${of("font-family")};font-weight:${of("font-weight")};src:${source.replace(whole, () => `url("${data}")`)}}`;
}

/** What a board that is running needs when the theme or the fonts of capy change. */
export async function liveCss() {
  const font = await fontCss("--font-mono").catch(() => "");
  return themeCss() + font;
}

export function boardDocument(html, { theme = "", font = "", title = "" } = {}, parser = new DOMParser()) {
  const doc = parser.parseFromString(String(html ?? ""), "text/html");
  for (const el of doc.querySelectorAll("meta[http-equiv], base, link")) el.remove();
  const make = (tag, text, attributes = {}) => {
    const el = doc.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) el.setAttribute(name, value);
    el.textContent = text;
    return el;
  };
  const labels = JSON.stringify({ previous: t("Anterior"), next: t("Siguiente"), filter: t("Filtrar"), recommended: t("Recomendada") });
  doc.documentElement.lang ||= document.documentElement.lang;
  doc.head.prepend(
    make("meta", "", { "http-equiv": "Content-Security-Policy", content: BOARD_CSP }),
    make("meta", "", { charset: "utf-8" }),
    make("title", title),
    make("style", font),
    make("style", theme, { id: "capy-theme" }),
    make("style", look),
    make("script", runtime.replace("/* capy:text */ {}", () => labels)),
  );
  // Last, so each component finds its children.
  doc.body.append(make("script", COMPONENTS.map(({ source }) => `{${source}}`).join("\n")));
  return `<!doctype html>${doc.documentElement.outerHTML}`;
}
