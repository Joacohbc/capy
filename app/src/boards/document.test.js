// @vitest-environment happy-dom
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { BOARD_CSP, boardDocument, COMPONENTS, componentsText, fontFaces } from "@/boards/document.js";

// A browser does not run what it parses; happy-dom does unless told.
window.happyDOM.settings.disableJavaScriptEvaluation = true;
window.happyDOM.settings.disableCSSFileLoading = true;

const parse = (html, options) => new DOMParser().parseFromString(boardDocument(html, options), "text/html");
const sent = [];
const press = (el) => el.dispatchEvent(new MouseEvent("click", { bubbles: true }));

describe("the document of a board", () => {
  it("begins with the policy, before any code of the agent", () => {
    const doc = parse("<script>first()</script><p>hi</p>");
    expect(doc.head.firstElementChild.getAttribute("content")).toBe(BOARD_CSP);
    const scripts = [...doc.querySelectorAll("script")].map((el) => el.textContent);
    expect(scripts.findIndex((text) => text.includes("new CustomEvent(\"capy\""))).toBeLessThan(scripts.findIndex((text) => text.includes("first()")));
    expect(scripts.findIndex((text) => text.includes('capy.define("capy-tabs"'))).toBeLessThan(scripts.findIndex((text) => text.includes("first()")));
  });

  it("never reads the HTML of the agent in capy's window", () => {
    const nested = `<p>${"<b>".repeat(50)}${"<p>x".repeat(50)}`;
    const reads = [vi.spyOn(DOMParser.prototype, "parseFromString"), vi.spyOn(document, "createElement"), vi.spyOn(Range.prototype, "createContextualFragment")];
    expect(boardDocument(nested).endsWith(nested)).toBe(true);
    for (const read of reads) expect(read).not.toHaveBeenCalled();
    vi.restoreAllMocks();
  });

  it("keeps the language the page says", () => {
    document.documentElement.lang = "es";
    expect(boardDocument("<p>x</p>")).toMatch(/^<!doctype html><html lang="es">/);
    expect(boardDocument('<!doctype html><html lang="fr"><p>x</p>')).toMatch(/^<!doctype html><html><head>/);
  });

  it("has the title as text and the theme where it can be changed", () => {
    const doc = parse("", { title: "</title><script>x()</script>", theme: ":root{--fg:red}" });
    expect(doc.title).toBe("</title><script>x()</script>");
    expect(doc.querySelector("#capy-theme").textContent).toBe(":root{--fg:red}");
  });

  it("has no source that would close its own script", () => {
    for (const { source } of COMPONENTS) expect(source).not.toMatch(/<\/script/i);
  });

  it("has the same policy as the engine", () => {
    const rust = readFileSync(join(process.cwd(), "../crates/capy-core/src/control/board.rs"), "utf8");
    const [, policy] = rust.match(/pub const CSP: &str = "([\s\S]*?)";/);
    expect(policy.replace(/\\\n\s*/g, "")).toBe(`sandbox allow-scripts allow-same-origin; ${BOARD_CSP}`);
  });
});

describe("the components", () => {
  beforeAll(() => {
    document.addEventListener("capy", ({ detail }) => sent.push(JSON.parse(detail)));
    vi.spyOn(console, "error").mockImplementation(() => {});
    const scripts = parse("").querySelectorAll("script");
    for (const { textContent } of scripts) (0, eval)(textContent);
    expect(customElements.get("capy-tabs")).toBeUndefined();
    document.dispatchEvent(new Event("readystatechange"));
  });
  beforeEach(() => {
    sent.length = 0;
    document.body.replaceChildren();
  });
  const put = (html) => {
    const host = document.createElement("div");
    host.innerHTML = html;
    document.body.append(host);
    return host.firstElementChild;
  };

  it("are the ones the agent reads about, each with an example that works", () => {
    expect(COMPONENTS.map(({ tag }) => tag)).toEqual(["button", "callout", "card", "checklist", "code", "compare", "file", "progress", "steps", "table", "tabs"].map((name) => `capy-${name}`));
    for (const { tag, description, example } of COMPONENTS) {
      expect(componentsText()).toContain(`${tag}: ${description}\n  ${example}`);
      expect(put(example).localName).toBe(tag);
      expect(customElements.get(tag), tag).toBeDefined();
    }
    expect(sent).toEqual([]);
  });

  it("go through steps, and stop at both ends", () => {
    const el = put('<capy-steps><section label="A">1</section><section label="B">2</section></capy-steps>');
    const [back, next] = el.querySelectorAll("button");
    const state = () => [el.querySelector("strong").textContent, back.disabled, next.disabled, [...el.querySelectorAll("section")].map((s) => s.hidden)];
    expect(state()).toEqual(["1/2 · A", true, false, [false, true]]);
    next.focus();
    press(next);
    expect(state()).toEqual(["2/2 · B", false, true, [true, false]]);
    expect(document.activeElement, "the keyboard is not lost with a disabled button").toBe(back);
  });

  it("change tab with the mouse and the arrows", () => {
    const el = put('<capy-tabs><section label="A">1</section><section label="B">2</section></capy-tabs>');
    const tabs = [...el.querySelectorAll("[role=tab]")];
    const chosen = () => tabs.findIndex((tab) => tab.getAttribute("aria-selected") === "true");
    press(tabs[1]);
    expect(chosen()).toBe(1);
    tabs[1].focus();
    tabs[1].dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    expect([chosen(), document.activeElement]).toEqual([0, tabs[0]]);
  });

  it("sort by number and filter the rows of a table", () => {
    const el = put("<capy-table filter><table><thead><tr><th>N</th></tr></thead><tbody><tr><td>10</td></tr><tr><td>9</td></tr></tbody></table></capy-table>");
    const rows = () => [...el.querySelectorAll("tbody tr")].filter((row) => !row.hidden).map((row) => row.textContent);
    const button = el.querySelector("th button");
    press(button);
    expect(rows()).toEqual(["9", "10"]);
    press(button);
    expect(rows()).toEqual(["10", "9"]);
    const box = el.querySelector("input");
    box.value = "9";
    box.dispatchEvent(new Event("input", { bubbles: true }));
    expect(rows()).toEqual(["9"]);
  });

  it("sort decimals and negative numbers by their value, and text by its numbers", () => {
    const sorted = (cells) => {
      const el = put(`<capy-table><table><thead><tr><th>N</th></tr></thead><tbody>${cells.map((cell) => `<tr><td>${cell}</td></tr>`).join("")}</tbody></table></capy-table>`);
      press(el.querySelector("th button"));
      return [...el.querySelectorAll("tbody tr")].map((row) => row.textContent);
    };
    expect(sorted(["1.25", "1.5", "-3", "2", "-10"])).toEqual(["-10", "-3", "1.25", "1.5", "2"]);
    expect(sorted(["1.5 ms", "-3 ms", "1.25 ms", "-10 ms"])).toEqual(["-10 ms", "-3 ms", "1.25 ms", "1.5 ms"]);
    expect(sorted(["1,200", "900", "1,5"])).toEqual(["1,5", "900", "1,200"]);
    expect(sorted(["1.10.0", "1.9.0"])).toEqual(["1.9.0", "1.10.0"]);
    expect(sorted(["v10", "v9"])).toEqual(["v9", "v10"]);
  });

  it("count the ticks and move the bar", () => {
    const list = put("<capy-checklist><ul><li>a</li><li checked>b</li></ul></capy-checklist>");
    expect(list.querySelector("small").textContent).toBe("1/2");
    const box = list.querySelector("input");
    box.checked = true;
    box.dispatchEvent(new Event("change", { bubbles: true }));
    expect(list.querySelector("small").textContent).toBe("2/2");
    const bar = put('<capy-progress value="7" max="14" label="Files"></capy-progress>');
    expect(bar.querySelector("b").textContent).toBe("50%");
    bar.setAttribute("value", "99");
    expect(bar.querySelector("b").textContent).toBe("100%");
  });

  it("keep code as it was written, without the indent they share", () => {
    const el = put('<capy-code start="12">\n  if (a)\n    b();\n</capy-code>');
    expect(el.querySelector("code").textContent).toBe("if (a)\n  b();\n");
    expect([...el.querySelectorAll("[data-line]")].map((row) => row.dataset.line)).toEqual(["12", "13"]);
  });

  it("ask capy for one thing: a file", () => {
    press(put('<capy-file path="a.js" line="3" end="5"></capy-file>').querySelector("button"));
    expect(sent).toEqual([{ type: "open", path: "a.js", line: 3, end: 5 }]);
  });

  it("keep a button whose text changes", async () => {
    const el = put("<capy-button>Play</capy-button>");
    el.querySelector("button").focus();
    el.textContent = "Pause";
    el.toggleAttribute("disabled", false);
    await new Promise((resolve) => setTimeout(resolve));
    expect(el.querySelector("button").textContent).toBe("Pause");
    el.textContent = "Stop";
    el.toggleAttribute("disabled", true);
    expect(el.innerHTML).toContain("Stop</button>");
    expect(el.querySelector("button").disabled).toBe(true);
  });

  it("write anything as an error without failing", () => {
    console.error("a", Object.create(null), Symbol("s"), { n: 1 }, new Error("e"), undefined);
    const loop = {};
    loop.self = loop;
    console.error(loop, null);
    expect(sent.map(({ text }) => text)).toEqual(['a {} Symbol(s) {"n":1} Error: e undefined', "[object Object] null"]);
  });

  it("tell capy the errors of the board", () => {
    const before = boardDocument("<p>mine</p>").split("\n").indexOf("<p>mine</p>");
    const page = window.location.href;
    window.dispatchEvent(new ErrorEvent("error", { message: "boom", filename: page, lineno: before + 3 }));
    window.location.hash = "#more";
    window.dispatchEvent(new ErrorEvent("error", { message: "worker", filename: "blob:x", lineno: 2 }));
    window.dispatchEvent(new ErrorEvent("error", { message: "of capy", filename: page, lineno: before - 1 }));
    console.error("bad", 1);
    expect(sent).toEqual([{ type: "error", text: "boom (line 3)" }, { type: "error", text: "worker (line 2)" }, { type: "error", text: "of capy" }, { type: "error", text: "bad 1" }]);
  });
});

it("names the faces of the fonts that capy uses now, without their data", () => {
  const style = document.createElement("style");
  style.textContent = '@font-face{font-family:"One";font-weight:400;src:local("One"),url("/one.woff2")} @font-face{font-family:"Two";font-weight:400;src:local("Two"),url("/two.woff2")} @font-face{font-family:"Two";font-weight:700;src:url("/bold.woff2")}';
  document.head.append(style);
  document.documentElement.style.setProperty("--font-ui", '"One", sans-serif');
  document.documentElement.style.setProperty("--font-mono", '"Two", monospace');
  const one = { family: "One", weight: "400", path: "/one.woff2" };
  expect(fontFaces("<p>x</p>")).toEqual([one]);
  expect(fontFaces("<pre>x</pre>")).toEqual([one, { family: "Two", weight: "400", path: "/two.woff2" }]);
  expect(fontFaces()).toHaveLength(2);
  style.remove();
});

it("leaves room for the fonts before anything of the agent", () => {
  const html = boardDocument('<head><style id="capy-fonts"></style></head><p>x</p>');
  expect(html.indexOf('<style id="capy-fonts"></style>')).toBeLessThan(html.indexOf("<script>"));
});

it("has no muted text over the tint of a callout, where it is hard to read", () => {
  const look = readFileSync(join(process.cwd(), "src/boards/board.css"), "utf8");
  const rules = [...look.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, selector, body]) => [selector.trim(), body]);
  // These have a background of their own.
  const onTheirOwn = ["::placeholder", "capy-table th > button::after", "capy-code span[data-line]::before"];
  const muted = rules.filter(([, body]) => /(^|[\s;])color: var\(--fg-muted\)/.test(body)).map(([selector]) => selector).filter((one) => !onTheirOwn.includes(one));
  const [[inCallout]] = rules.filter(([selector, body]) => selector.startsWith("capy-callout") && body.includes("color: var(--fg);"));
  expect(muted).toContain("small");
  for (const selector of muted) expect(inCallout, selector).toContain(selector);
  expect(rules.find(([selector]) => selector === ":not(pre) > code")[1], "over its chip").toContain("color: var(--fg);");
});
