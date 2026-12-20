// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";
import { hydrateDocJson, serializeDocJson, serializeToMarkdown } from "@/notes/doc.js";
import { adjacentChip, blocksFromDom, removeChipNode, renderBlocks } from "@/notes/dom.js";

const TOKEN = "p1";
const text = (t, marks = {}) => ({ type: "text", text: t, bold: false, italic: false, underline: false, strike: false, code: false, link: null, ...marks });

const docJson = {
  version: 3,
  title: "Prueba",
  blocks: [
    { id: "b1", type: "heading", level: 2, children: [text("Título")] },
    { id: "b2", type: "paragraph", children: [text("Hola "), text("mundo", { bold: true, italic: true }), text(" y "), text("link", { link: "https://x.dev" })] },
    { id: "b3", type: "bullet", indent: 1, children: [text("Ver "), { type: "chip", id: "n1", archivePath: "assets/01-shot.png", assetName: "shot.png", caption: "cap", width: 800, height: 400, sizeBytes: 9 }, text(" ahí")] },
    { id: "b4", type: "check", checked: true, children: [text("hecho", { strike: true })] },
    { id: "b5", type: "numbered", children: [text("uno")] },
    { id: "b6", type: "codeblock", children: [text("let a = 1;\nlet b = 2;")] },
    { id: "b7", type: "divider", future: "v4" },
    { id: "b8", type: "table", rows: [[[text("A", { bold: true })], [text("B", { bold: true })]], [[text("1")], [text("x", { code: true })]]] },
    { id: "b9", type: "quote", children: [text("línea 1\nlínea 2")] },
  ],
};

const lookup = new Map([["assets/01-shot.png", { assetName: "shot.png", stagedName: "load-01-shot.png", relPath: "load-01-shot.png", width: 0, height: 0, sizeBytes: 9 }]]);

function roundTrip(doc) {
  const root = document.createElement("div");
  renderBlocks(root, doc.blocks, TOKEN);
  return { title: doc.title, blocks: blocksFromDom(root, { token: TOKEN }) };
}

describe("notes dom", () => {
  it("renders and reads back the same doc.json and markdown", () => {
    const doc = hydrateDocJson(docJson, lookup);
    const back = roundTrip(doc);
    expect(serializeDocJson(back)).toBe(serializeDocJson(doc));
    expect(serializeToMarkdown(back)).toBe(serializeToMarkdown(doc));
    expect(JSON.parse(serializeDocJson(back)).blocks[6]).toEqual({ future: "v4", id: "b7", type: "divider" });
  });

  it("keeps capy's golden markdown and doc.json output", () => {
    const back = roundTrip(hydrateDocJson(docJson, lookup));
    const expectedMarkdown = `## Título

Hola ***mundo*** y [link](https://x.dev)

  - Ver ![cap](assets/01-shot.png) ahí

- [x] ~~hecho~~

1. uno

\`\`\`
let a = 1;
let b = 2;
\`\`\`

---

| **A** | **B** |
| --- | --- |
| 1 | \`x\` |

> línea 1
> línea 2
`;
    const expectedDocJson = `{
  "version": 3,
  "title": "Prueba",
  "blocks": [
    {
      "id": "b1",
      "type": "heading",
      "level": 2,
      "children": [
        {
          "type": "text",
          "text": "Título",
          "bold": false,
          "italic": false,
          "underline": false,
          "strike": false,
          "code": false,
          "link": null
        }
      ]
    },
    {
      "id": "b2",
      "type": "paragraph",
      "children": [
        {
          "type": "text",
          "text": "Hola ",
          "bold": false,
          "italic": false,
          "underline": false,
          "strike": false,
          "code": false,
          "link": null
        },
        {
          "type": "text",
          "text": "mundo",
          "bold": true,
          "italic": true,
          "underline": false,
          "strike": false,
          "code": false,
          "link": null
        },
        {
          "type": "text",
          "text": " y ",
          "bold": false,
          "italic": false,
          "underline": false,
          "strike": false,
          "code": false,
          "link": null
        },
        {
          "type": "text",
          "text": "link",
          "bold": false,
          "italic": false,
          "underline": false,
          "strike": false,
          "code": false,
          "link": "https://x.dev"
        }
      ]
    },
    {
      "id": "b3",
      "type": "bullet",
      "indent": 1,
      "children": [
        {
          "type": "text",
          "text": "Ver ",
          "bold": false,
          "italic": false,
          "underline": false,
          "strike": false,
          "code": false,
          "link": null
        },
        {
          "type": "chip",
          "id": "n1",
          "archivePath": "assets/01-shot.png",
          "assetName": "shot.png",
          "caption": "cap",
          "width": 800,
          "height": 400,
          "sizeBytes": 9
        },
        {
          "type": "text",
          "text": " ahí",
          "bold": false,
          "italic": false,
          "underline": false,
          "strike": false,
          "code": false,
          "link": null
        }
      ]
    },
    {
      "id": "b4",
      "type": "check",
      "checked": true,
      "children": [
        {
          "type": "text",
          "text": "hecho",
          "bold": false,
          "italic": false,
          "underline": false,
          "strike": true,
          "code": false,
          "link": null
        }
      ]
    },
    {
      "id": "b5",
      "type": "numbered",
      "children": [
        {
          "type": "text",
          "text": "uno",
          "bold": false,
          "italic": false,
          "underline": false,
          "strike": false,
          "code": false,
          "link": null
        }
      ]
    },
    {
      "id": "b6",
      "type": "codeblock",
      "children": [
        {
          "type": "text",
          "text": "let a = 1;\\nlet b = 2;",
          "bold": false,
          "italic": false,
          "underline": false,
          "strike": false,
          "code": false,
          "link": null
        }
      ]
    },
    {
      "future": "v4",
      "id": "b7",
      "type": "divider"
    },
    {
      "id": "b8",
      "type": "table",
      "rows": [
        [
          [
            {
              "type": "text",
              "text": "A",
              "bold": true,
              "italic": false,
              "underline": false,
              "strike": false,
              "code": false,
              "link": null
            }
          ],
          [
            {
              "type": "text",
              "text": "B",
              "bold": true,
              "italic": false,
              "underline": false,
              "strike": false,
              "code": false,
              "link": null
            }
          ]
        ],
        [
          [
            {
              "type": "text",
              "text": "1",
              "bold": false,
              "italic": false,
              "underline": false,
              "strike": false,
              "code": false,
              "link": null
            }
          ],
          [
            {
              "type": "text",
              "text": "x",
              "bold": false,
              "italic": false,
              "underline": false,
              "strike": false,
              "code": true,
              "link": null
            }
          ]
        ]
      ]
    },
    {
      "id": "b9",
      "type": "quote",
      "children": [
        {
          "type": "text",
          "text": "línea 1\\nlínea 2",
          "bold": false,
          "italic": false,
          "underline": false,
          "strike": false,
          "code": false,
          "link": null
        }
      ]
    }
  ]
}`;
    expect(serializeToMarkdown(back)).toBe(expectedMarkdown);
    expect(serializeDocJson(back)).toBe(expectedDocJson);
  });

  it("drops images that belong to another note", () => {
    const root = document.createElement("div");
    renderBlocks(root, hydrateDocJson(docJson, lookup).blocks, "other");
    const blocks = blocksFromDom(root, { token: TOKEN });
    expect(blocks[2].children.map((r) => r.type)).toEqual(["text"]);
  });

  it("reads pasted HTML lists, checks and marks", () => {
    const root = document.createElement("div");
    root.innerHTML = `<h3>Plan</h3><p>Uno <b>dos</b>\n  tres</p><ul><li>a<ul><li>b</li></ul></li><li><input type="checkbox" checked> c</li></ul><ol><li>x</li></ol><div><div>suelto</div></div>`;
    const blocks = blocksFromDom(root, { foreign: true });
    expect(blocks.map((b) => [b.type, b.indent ?? 0])).toEqual([["heading", 0], ["paragraph", 0], ["bullet", 0], ["bullet", 1], ["check", 0], ["numbered", 0], ["paragraph", 0]]);
    expect(blocks[1].children.map((r) => [r.text, r.bold])).toEqual([["Uno ", false], ["dos", true], [" tres", false]]);
    expect(blocks[4].checked).toBe(true);
  });

  it("keeps video and audio chips and bumps the format to v4 only for them", () => {
    const media = new Map([
      ["assets/01-clip.mp4", { assetName: "clip.mp4", stagedName: "load-01-clip.mp4", relPath: "load-01-clip.mp4", width: 0, height: 0, sizeBytes: 99 }],
      ["assets/02-voz.opus", { assetName: "voz.opus", stagedName: "load-02-voz.opus", relPath: "load-02-voz.opus", width: 0, height: 0, sizeBytes: 9 }],
    ]);
    const raw = { version: 4, title: "M", blocks: [{ id: "m1", type: "paragraph", children: [
      { type: "chip", id: "v1", archivePath: "assets/01-clip.mp4", assetName: "clip.mp4", caption: "demo", sizeBytes: 99, media: "video" },
      text(" y "),
      { type: "chip", id: "a1", archivePath: "assets/02-voz.opus", assetName: "voz.opus", sizeBytes: 9 },
    ] }] };
    const back = roundTrip(hydrateDocJson(raw, media));
    const json = JSON.parse(serializeDocJson(back));
    expect(json.version).toBe(4);
    expect(json.blocks[0].children.map((c) => c.media)).toEqual(["video", undefined, "audio"]);
    expect(serializeToMarkdown(back)).toContain("[Video: demo](assets/01-clip.mp4) y [Audio: voz.opus](assets/02-voz.opus)");
    expect(JSON.parse(serializeDocJson(roundTrip(hydrateDocJson(docJson, lookup)))).version).toBe(3);
  });

  it("leaves caret slots before a leading chip, between chips and after a trailing chip", () => {
    const chip = (id) => ({ type: "chip", id, archivePath: "assets/01-shot.png", assetName: "shot.png", sizeBytes: 9 });
    const raw = { version: 3, title: "C", blocks: [
      { id: "c1", type: "paragraph", children: [text("fin "), chip("n1"), chip("n2")] },
      { id: "c2", type: "paragraph", children: [chip("n3"), text(" inicio")] },
      { id: "c3", type: "paragraph", children: [chip("n4")] },
    ] };
    const doc = hydrateDocJson(raw, lookup);
    const root = document.createElement("div");
    renderBlocks(root, doc.blocks, TOKEN);
    const nodesOf = (el) => [...el.childNodes].map((n) => (n.nodeType === 3 ? n.data : n.className));
    expect(nodesOf(root.children[0])).toEqual(["fin ", "nchip", "\u200b", "nchip", "\u200b"]);
    expect(nodesOf(root.children[1])).toEqual(["\u200b", "nchip", " inicio"]);
    expect(nodesOf(root.children[2])).toEqual(["\u200b", "nchip", "\u200b"]);
    expect(serializeDocJson(roundTrip(doc))).toBe(serializeDocJson(doc));
  });

  it("finds and removes adjacent chips at block start or end across zero-width slots", () => {
    const chip = (id) => ({ type: "chip", id, archivePath: "assets/01-shot.png", assetName: "shot.png", sizeBytes: 9 });
    const raw = { version: 3, title: "D", blocks: [
      { id: "d1", type: "paragraph", children: [chip("n1")] },
      { id: "d2", type: "paragraph", children: [chip("n2"), text(" hola")] },
    ] };
    const doc = hydrateDocJson(raw, lookup);
    const root = document.createElement("div");
    renderBlocks(root, doc.blocks, TOKEN);

    const solo = root.children[0];
    const [zwBefore, soloChip, zwAfter] = solo.childNodes;
    expect(adjacentChip(solo, zwBefore, 0, 1)).toBe(soloChip);
    expect(adjacentChip(solo, zwBefore, 1, 1)).toBe(soloChip);
    expect(adjacentChip(solo, zwAfter, 1, -1)).toBe(soloChip);
    expect(adjacentChip(solo, zwAfter, 0, -1)).toBe(soloChip);
    expect(adjacentChip(solo, zwBefore, 0, -1)).toBeNull();
    expect(adjacentChip(solo, zwAfter, 1, 1)).toBeNull();

    const caret = removeChipNode(soloChip, solo);
    expect(solo.querySelector(".nchip")).toBeNull();
    expect(solo.querySelector("br")).not.toBeNull();
    expect(caret).toEqual({ node: solo, offset: 0 });

    const lead = root.children[1];
    const [leadZw, leadChip, leadText] = lead.childNodes;
    expect(adjacentChip(lead, leadText, 0, -1)).toBe(leadChip);
    expect(adjacentChip(lead, leadText, 1, -1)).toBeNull();
    expect(adjacentChip(lead, leadZw, 1, 1)).toBe(leadChip);
    const nextCaret = removeChipNode(leadChip, lead);
    expect(lead.querySelector(".nchip")).toBeNull();
    expect(nextCaret).toEqual({ node: leadText, offset: 0 });
  });

  it("assigns stable ids to new elements", () => {
    const root = document.createElement("div");
    root.innerHTML = "<p>nuevo</p>";
    const [first] = blocksFromDom(root, { assignIds: true });
    expect(root.firstChild.dataset.id).toBe(first.id);
    expect(blocksFromDom(root)[0].id).toBe(first.id);
  });
});
