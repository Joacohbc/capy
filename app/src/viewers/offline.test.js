// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { plainLinks } from "@/viewers/markdown.js";
import { isSharedMemory, linkRemoteImages, loadsNothing } from "@/viewers/offline.js";

describe("a document that must not use the network", () => {
  it("shows remote images as links, and keeps the local ones", () => {
    const root = document.createElement("div");
    root.innerHTML = '<img data-src="https://a.example/x.png?d=1" alt="Plan"><img data-src="HTTPS://a.example/y.png"><img data-src="http://a.example/w.png" alt="Plain"><img data-src="local.png"><a href="https://b.example"><img data-src="https://a.example/z.png" alt="In a link"></a>';
    linkRemoteImages(root);
    expect([...root.querySelectorAll("img")].map((img) => img.dataset.src)).toEqual(["local.png"]);
    expect([...root.querySelectorAll("a")].map((a) => [a.getAttribute("href"), a.textContent])).toEqual([["https://a.example/x.png?d=1", "Plan"], ["HTTPS://a.example/y.png", "HTTPS://a.example/y.png"], ["http://a.example/w.png", "Plain"], ["https://b.example", "In a link"]]);
  });

  it("draws its diagrams in a page that blocks the network", () => {
    const policy = readFileSync(join(process.cwd(), "diagram.html"), "utf8").match(/Content-Security-Policy" content="([^"]*)"/)[1];
    expect(policy.split("; ")).toEqual(["default-src 'none'", "script-src 'self'", "style-src 'self' 'unsafe-inline'", "font-src 'self'", "base-uri 'none'", "form-action 'none'"]);
  });

  it("does not show a drawing that would load something", () => {
    const refused = [
      '<image href="https://a.example/x"/>', '<image xlink:href="https://a.example/x"/>', '<use href="https://a.example/x#a"/>', '<feImage href="https://a.example/x"/>',
      '<style>.a{background:url("https://a.example/x")!important}</style>', "<style>@import 'x';</style>", "<style>.a{background:\\75rl(x)}</style>", "<style>.a{background:-webkit-image-set('x' 1x)}</style>",
      '<g style="background:url&lpar;https://a.example/x)"/>', '<rect fill="URL( https://a.example/x)"/>', '<rect filter="url(//a.example/x#f)"/>', '<animate attributeName="href" to="x"/>',
      '<foreignObject><img src="x"></foreignObject>', '<foreignObject><table background="x"></table></foreignObject>', '<foreignObject><iframe srcdoc="x"></iframe></foreignObject>', '<foreignObject><input type="image" src="x"></foreignObject>',
    ];
    for (const inside of refused) expect(loadsNothing(`<svg>${inside}</svg>`), inside).toBe(false);
  });

  it("opens the links of a drawing as those of the document, never in the page of capy", () => {
    const root = document.createElement("div");
    root.innerHTML = '<svg><a xlink:href="/diagram.html"><text>x</text></a><a href="https://b.example"></a><a></a></svg>';
    plainLinks(root);
    expect([...root.querySelectorAll("a[href]")].map((a) => a.getAttribute("href"))).toEqual(["/diagram.html", "https://b.example"]);
    expect(root.innerHTML).not.toContain("xlink");
  });

  it("knows what the agents of a Space wrote", () => {
    expect(isSharedMemory("/h/.local/state/capy/space-memory/s1/memory/api.md")).toBe(true);
    expect(isSharedMemory("/h/capy/README.md")).toBe(false);
  });

  it("shows the usual drawings", () => {
    const inside = '<style>#d .n rect{fill:#333;filter:url(#d-shadow)} .m{marker-end:url("#d-end")}</style><defs><marker id="d-end"><path d="M0 0"/></marker></defs><g class="n" style="fill:rgb(1, 2, 3)"><rect/><path marker-end="url(#d-end)"/></g><use href="#d-end"/><a xlink:href="https://b.example"><text>x</text></a><foreignObject><div><span class="nodeLabel"><p>a<br/>b</p></span></div></foreignObject>';
    expect(loadsNothing(`<svg>${inside}</svg>`)).toBe(true);
  });
});
