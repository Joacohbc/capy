// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";
import { linkRemoteImages, mayLoad } from "@/viewers/markdown.js";

describe("a document that must not use the network", () => {
  it("shows remote images as links, and keeps the local ones", () => {
    const root = document.createElement("div");
    root.innerHTML = '<img data-src="https://a.example/x.png?d=1" alt="Plan"><img data-src="HTTPS://a.example/y.png"><img data-src="local.png"><a href="https://b.example"><img data-src="https://a.example/z.png" alt="In a link"></a>';
    linkRemoteImages(root);
    expect([...root.querySelectorAll("img")].map((img) => img.dataset.src)).toEqual(["local.png"]);
    expect([...root.querySelectorAll("a")].map((a) => [a.getAttribute("href"), a.textContent])).toEqual([["https://a.example/x.png?d=1", "Plan"], ["HTTPS://a.example/y.png", "HTTPS://a.example/y.png"], ["https://b.example", "In a link"]]);
  });

  it("does not draw a diagram that could load something", () => {
    const hidden = 'A@{ im%%{init: {}}%%g: "https:a.example/x" }';
    for (const diagram of [hidden, 'A@{ img: "https:a.example/x" }', 'A@{ shape: image, img: "https:/a.example/x" }', "A[<IMG SRC='x'>]", 'A["<video poster = x>"]', "style A background:\\75rl(https:a.example)", "style A background:image-set('x')", 'A@{ "\\x69mg": "x" }', 'A@{ img: "https://a.example/x" }', "style A background:url(x)", "%%{init: {'themeCSS': '@import x'}}%%", 'A@{ img: "https:\\/\\/a.example" }', 'A@{ img: "\\x68ttps:" }']) expect(mayLoad(diagram), diagram).toBe(true);
    for (const diagram of ["flowchart LR\n  A[App] --> B[(Cache)]", 'A["one\\ntwo"] --> B{and/or}', "sequenceDiagram\n  A->>B: GET http://localhost/users", "A[Docker image] --> B[src/url.js]", "style A fill:#333;"]) expect(mayLoad(diagram), diagram).toBe(false);
  });
});
