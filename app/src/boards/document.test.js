// @vitest-environment happy-dom
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { BOARD_CSP, boardDocument, COMPONENTS, componentsText, liveCss } from "@/boards/document.js";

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
    expect(scripts.at(-1)).toContain('capy.define("capy-tabs"');
  });

  it("removes what could change its policy or its address", () => {
    const doc = parse('<meta http-equiv="refresh" content="0;url=data:,"><base href="data:,"><link rel="preconnect" href="data:,"><p>hi</p>');
    expect(doc.querySelectorAll("meta[http-equiv]")).toHaveLength(1);
    expect(doc.querySelectorAll("base, link")).toHaveLength(0);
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
    expect(policy.replace(/\\\n\s*/g, "")).toBe(BOARD_CSP);
  });
});

describe("the components", () => {
  beforeAll(() => {
    document.addEventListener("capy", ({ detail }) => sent.push(JSON.parse(detail)));
    vi.spyOn(console, "error").mockImplementation(() => {});
    const scripts = parse("").querySelectorAll("script");
    for (const { textContent } of scripts) (0, eval)(textContent);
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

  it("tell capy the errors of the board", () => {
    window.dispatchEvent(new ErrorEvent("error", { message: "boom", lineno: 3 }));
    console.error("bad", 1);
    expect(sent).toEqual([{ type: "error", text: "boom (line 3)" }, { type: "error", text: "bad 1" }]);
  });
});

it("sends a running board the faces of the font that capy uses now", async () => {
  const style = document.createElement("style");
  style.textContent = '@font-face{font-family:"One";font-weight:400;src:url("/one.woff2")} @font-face{font-family:"Two";font-weight:400;src:url("/two.woff2")}';
  document.head.append(style);
  vi.stubGlobal("fetch", async (url) => ({ blob: async () => new Blob([String(url)]) }));
  document.documentElement.style.setProperty("--font-ui", '"Two", sans-serif');
  document.documentElement.style.setProperty("--font-mono", '"Two", monospace');
  const css = await liveCss();
  expect(css).toMatch(/^:root\{.*--font-ui:"Two", sans-serif/);
  expect(css.match(/@font-face/g)).toHaveLength(1);
  expect(css).toMatch(/font-family:"?Two"?;font-weight:400;src:url\("data:/);
  vi.unstubAllGlobals();
  style.remove();
});
