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
    const label = (html) => `flowchart LR\n  A["${html}"]`;
    const refused = [
      'A@{ im%%{init: {}}%%g: "https:a.example/x" }', 'A@{ img: "https:a.example/x" }', 'A@{ shape: image, img: "https:/a.example/x" }', 'A@{ "\\x69mg": "x" }',
      "A[<IMG SRC='x'>]", label("<video poster = x>"), label("<b style='color:red'>x</b>"), label("<svg/onload=x>"), label("<<b style='x'>>"),
      label("<b style='background:url&lpar;https://a.example/x)'>x</b>"), label("&lt;img src&equals;x&gt;"), label("&#60;b"), label("&ltb"), label("#60;b"), label("#lt;b"), label("ﬂ°°60¶ßb"),
      "classDiagram\n  class List~img src='x'~",
      "style A background:url(x)", "style A background:\\75rl(https:a.example)", "style A background:url#40;x)", "style A fill:#117;rl(x)", "style A background:image-set('x')", "style A background:-webkit-cross-fade('x')",
      "%%{init: {'themeCSS': '@import x'}}%%", "---\nconfig:\n  themeCSS: x\n---\nflowchart LR",
      'sequenceDiagram\n  participant A\n  properties A: {"icon": "https://a.example/x"}', "sequenceDiagram\n  details A: heading", "sequenceDiagram\n  properties\tA: {'class': 'x'}",
    ];
    for (const diagram of refused) expect(mayLoad(diagram), diagram).toBe(true);
  });

  it("draws the usual diagrams", () => {
    const drawn = [
      "flowchart LR\n  A[App] --> B[(Cache)]\n  A -->|reads & writes| C{and/or}", 'flowchart TD\n  A["one\\ntwo<br>three<br/>four"] --> B["a < b && c > d"]',
      "sequenceDiagram\n  A->>B: GET http://localhost/users?id=1\n  B-->>A: 200\n  Note over A,B: see the details", "sequenceDiagram\n  A<<->>B: hi",
      "classDiagram\n  class List~T~\n  <<interface>> Shape\n  Shape <|-- Circle\n  Circle : +area() float", "erDiagram\n  USER ||--o{ ORDER : places", "stateDiagram-v2\n  [*] --> Idle",
      "A[Docker image] --> B[src/url.js]", "style A fill:#333;", "classDef hot fill:#f96,stroke:#333,color:rgb(1, 2, 3);\nclass A hot", "---\ntitle: Plan\n---\nflowchart LR\n  A --> B",
    ];
    for (const diagram of drawn) expect(mayLoad(diagram), diagram).toBe(false);
  });
});
