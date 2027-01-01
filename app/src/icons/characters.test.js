import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, it } from "vitest";

const ROOT = join(import.meta.dirname, "..", "..", "..");
const DRAWN = /[✎◫▭λ↻▶◀▾▸⛶✕✓▣↗›]/;
// Also plain text in most files: only alone, in quotes or between tags, and only where it was an icon.
const ALONE = /(["'`>}]\s*)[+–−•●○↓](\s*["'`<{]|\s\{)/;
const WITH_ALONE = /\/(palette\/.*|PdfViewer\.svelte|CompareView\.svelte|MarkdownViewer\.svelte|markdownExpand\.js|TerminalPanel\.svelte)$/;
const SEPARATOR = "› as a separator between names";
const ALLOWED = [
  { file: "app/src/App.svelte", text: "${where.space.name} › ${labelFor(where.tab)}", why: SEPARATOR },
  { file: "app/src/agents/AgentsView.svelte", text: "{e.space} › {e.label}", why: SEPARATOR },
  { file: "app/src/notices/NoticeBell.svelte", text: "${from.space} › ${from.tab}", why: SEPARATOR },
  { file: "app/src/control/handlers.js", text: "${a.space} › ${a.tab}", why: SEPARATOR },
  { file: "app/src/control/handlers.js", text: '.join(" › ")', why: SEPARATOR },
  { file: "app/src/App.svelte", text: "`${panel.name} ↗`", why: "the title of a command, which is only text" },
  { file: "app/src/git/CompareView.svelte", text: "+{totals.additions}", why: "the sign of a number" },
  { file: "app/src/viewers/MarkdownViewer.svelte", text: 'findTruncated ? "+" : ""', why: "more results than those counted" },
];

const blank = (text) => text.replace(/[^\n]/g, " ");
const withoutComments = (text) => text.replace(/<!--[\s\S]*?-->|\/\*[\s\S]*?\*\//g, blank).replace(/(?<![:"'`\\])\/\/[^\n]*/g, blank);

const LINES = ["app/src", "plugins"].flatMap((folder) =>
  readdirSync(join(ROOT, folder), { recursive: true })
    .map((name) => `${folder}/${name}`)
    .filter((file) => /\.(svelte|js|css)$/.test(file) && !/\.test\.js$|\/locales\/en\.js$/.test(file))
    .flatMap((file) => withoutComments(readFileSync(join(ROOT, file), "utf8")).split("\n").map((line, i) => ({ file, line, number: i + 1 }))),
);
const withoutAllowed = ({ file, line }) => ALLOWED.filter((one) => one.file === file).reduce((rest, one) => rest.replaceAll(one.text, ""), line);

it("uses no character as an icon", () => {
  const found = LINES.filter((one) => DRAWN.test(withoutAllowed(one)) || (WITH_ALONE.test(one.file) && ALONE.test(withoutAllowed(one))));
  expect(found.map(({ file, line, number }) => `${file}:${number} ${line.trim().slice(0, 80)}`)).toEqual([]);
});

it("has no exception that is not used", () => {
  expect(ALLOWED.filter(({ file, text }) => !LINES.some((one) => one.file === file && one.line.includes(text)))).toEqual([]);
});
