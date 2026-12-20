// @vitest-environment happy-dom
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import {
  MAX_ARCHIVE_BYTES, MAX_ASSET_BYTES, MAX_AUDIO_BYTES, MAX_BLOCKS, MAX_COMPRESSION_RATIO, MAX_DOC_JSON_VERSION, MAX_IMAGE_BYTES, MAX_IMAGES, MAX_TABLE_COLS, MAX_TABLE_ROWS, MAX_TEXT_CHARS, MAX_UNCOMPRESSED_BYTES,
  computeAssetPlan, hydrateDocJson, isReadOnlyVersion, listImageChips, makeImageChip, parseMetaJson, serializeDocJson, serializeToMarkdown, thresholdWarnings,
} from "@/notes/doc.js";
import { adjacentChip, blocksFromDom, removeChipNode, renderBlocks } from "@/notes/dom.js";
import { planPaste } from "@/notes/editing.js";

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

  it("accepts doc.json and meta.json as raw JSON strings", () => {
    const raw = JSON.stringify(docJson);
    const doc = hydrateDocJson(raw, lookup);
    expect(serializeDocJson(roundTrip(doc))).toBe(serializeDocJson(doc));
    expect(doc.title).toBe("Prueba");
    expect(parseMetaJson('{"version":4,"custom":1}')).toEqual({ version: 4, custom: 1 });
    expect(parseMetaJson("not json")).toEqual({});
    expect(parseMetaJson("[1,2]")).toEqual({});
    expect(parseMetaJson(null)).toEqual({});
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

  it("round-trips table colWidths and cellWrap through hydrate, DOM and serialize", () => {
    const raw = {
      version: 3,
      title: "Tabla",
      blocks: [{
        id: "t1",
        type: "table",
        future: { kept: true },
        colWidths: [120, null],
        cellWrap: "truncate",
        rows: [[[text("A", { bold: true })], [text("B", { bold: true })]], [[text("1")], [text("2")]]],
      }],
    };
    const doc = hydrateDocJson(raw, new Map());
    expect(doc.blocks[0].colWidths).toEqual([120, null]);
    expect(doc.blocks[0].cellWrap).toBe("truncate");
    expect(doc.blocks[0].extra).toEqual({ future: { kept: true } });

    const root = document.createElement("div");
    renderBlocks(root, doc.blocks, TOKEN);
    const table = root.querySelector("table");
    expect(table.dataset.colWidths).toBe("[120,null]");
    expect(table.dataset.cellWrap).toBe("truncate");
    expect(table.querySelector("colgroup col").style.width).toBe("120px");
    expect(root.querySelector("td").hasAttribute("title")).toBe(false);
    expect(serializeToMarkdown(doc)).toBe("| **A** | **B** |\n| --- | --- |\n| 1 | 2 |\n");

    const back = { title: doc.title, blocks: blocksFromDom(root, { token: TOKEN }) };
    const json = JSON.parse(serializeDocJson(back));
    expect(json.version).toBe(3);
    expect(json.blocks[0]).toMatchObject({ colWidths: [120, null], cellWrap: "truncate", future: { kept: true } });
  });

  it("serializes note snapshots without touching live focus and strips kbd-focus in decoration", () => {
    const src = readFileSync(join(import.meta.dirname, "NotePanel.svelte"), "utf8");
    const snapshot = src.slice(src.indexOf("function snapshot()"), src.indexOf("function record("));
    expect(snapshot).toContain("snapshotInnerHtml(root)");
    expect(snapshot).not.toContain("clearResizeFocus(root)");
    const decorate = src.slice(src.indexOf("function decorateTables()"), src.indexOf("function isPaste"));
    expect(decorate).toContain("clearResizeFocus(root)");
  });

  it("does not persist fitted display widths as table colWidths", () => {
    const raw = {
      version: 3,
      title: "Cortar",
      blocks: [{ id: "t3", type: "table", cellWrap: "truncate", rows: [[[text("A")], [text("B")]], [[text("1")], [text("2")]]] }],
    };
    const doc = hydrateDocJson(raw, new Map());
    expect(doc.blocks[0].colWidths).toBeUndefined();
    const json = JSON.parse(serializeDocJson(roundTrip(doc)));
    expect(json.blocks[0].cellWrap).toBe("truncate");
    expect("colWidths" in json.blocks[0]).toBe(false);
  });

  it("keeps future or invalid table fields raw in extra so they round-trip", () => {
    const raw = {
      version: 3,
      title: "",
      blocks: [
        { id: "t2", type: "table", rows: [[[text("x")]]], colWidths: [0, "x", 200], cellWrap: "clip", future: 1 },
        { id: "p2", type: "paragraph", children: [text("texto")], colWidths: [100], cellWrap: "truncate" },
      ],
    };
    const doc = hydrateDocJson(raw, new Map());
    expect(doc.blocks[0].colWidths).toBeUndefined();
    expect(doc.blocks[0].cellWrap).toBeUndefined();
    expect(doc.blocks[0].extra).toEqual({ colWidths: [0, "x", 200], cellWrap: "clip", future: 1 });
    expect(doc.blocks[1].colWidths).toBeUndefined();
    expect(doc.blocks[1].cellWrap).toBeUndefined();
    expect(doc.blocks[1].extra).toEqual({ colWidths: [100], cellWrap: "truncate" });
    const json = JSON.parse(serializeDocJson(roundTrip(doc)));
    expect(json.blocks[0]).toMatchObject({ colWidths: [0, "x", 200], cellWrap: "clip", future: 1 });
    expect(json.blocks[1]).toMatchObject({ colWidths: [100], cellWrap: "truncate" });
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

describe("notes forward compatibility", () => {
  it("keeps unknown chip fields and associated files through the DOM", () => {
    const futureLookup = new Map([
      ["assets/01-shot.png", { assetName: "shot.png", stagedName: "load-01-shot.png", relPath: "load-01-shot.png", width: 0, height: 0, sizeBytes: 9 }],
      ["assets/01-meta.json", { assetName: "meta.json", stagedName: "load-02-meta.json", relPath: "load-02-meta.json", width: 0, height: 0, sizeBytes: 4 }],
      ["assets/01-side.bin", { assetName: "side.bin", stagedName: "load-03-side.bin", relPath: "load-03-side.bin", width: 0, height: 0, sizeBytes: 3 }],
    ]);
    const rawChip = {
      type: "chip", id: "c1", archivePath: "assets/01-shot.png", assetName: "shot.png", caption: "cap",
      width: 800, height: 600, sizeBytes: 9, future: { paint: "red" },
      files: [
        { archivePath: "assets/01-meta.json", assetName: "meta.json" },
        { archivePath: "assets/01-side.bin", assetName: "side.bin" },
      ],
    };
    const raw = { version: 4, title: "Futuro", blocks: [{ id: "f1", type: "paragraph", children: [rawChip] }] };
    const doc = hydrateDocJson(raw, futureLookup);
    expect(doc.blocks[0].children[0].image.files.map((f) => f.stagedName)).toEqual(["load-02-meta.json", "load-03-side.bin"]);
    const back = roundTrip(doc);
    const chip = JSON.parse(serializeDocJson(back)).blocks[0].children[0];
    expect(chip).toEqual(rawChip);
    expect(serializeToMarkdown(back)).toBe("![cap](assets/01-shot.png)\n");
  });

  it("keeps associated files under their parent chip's NN- prefix after reordering", () => {
    const reorderLookup = new Map([
      ["assets/01-a.png", { assetName: "a.png", stagedName: "load-01-a.png", relPath: "load-01-a.png", width: 0, height: 0, sizeBytes: 1 }],
      ["assets/01-data.json", { assetName: "data.json", stagedName: "load-02-data.json", relPath: "load-02-data.json", width: 0, height: 0, sizeBytes: 2 }],
      ["assets/02-b.png", { assetName: "b.png", stagedName: "load-03-b.png", relPath: "load-03-b.png", width: 0, height: 0, sizeBytes: 3 }],
    ]);
    const raw = {
      version: 3,
      title: "Orden",
      blocks: [{ id: "r1", type: "paragraph", children: [
        { type: "chip", id: "a", archivePath: "assets/01-a.png", assetName: "a.png", sizeBytes: 1, files: [{ archivePath: "assets/01-data.json", assetName: "data.json" }] },
        { type: "chip", id: "b", archivePath: "assets/02-b.png", assetName: "b.png", sizeBytes: 3 },
      ] }],
    };
    const doc = hydrateDocJson(raw, reorderLookup);
    doc.blocks[0].children = [doc.blocks[0].children[1], doc.blocks[0].children[0]];
    const children = JSON.parse(serializeDocJson(doc)).blocks[0].children;
    expect(children[0].archivePath).toBe("assets/01-b.png");
    expect(children[1].archivePath).toBe("assets/02-a.png");
    expect(children[1].files).toEqual([{ archivePath: "assets/02-data.json", assetName: "data.json" }]);
  });

  it("keeps 100 blocks, a 30x12 table, long text and 25 chips", () => {
    const bigLookup = new Map();
    const longText = "x".repeat(MAX_TEXT_CHARS + 123);
    const blocks = [];
    for (let i = 0; i < 99; i++) {
      const children = [];
      if (i < 25) {
        const archivePath = `assets/${String(i + 1).padStart(2, "0")}-img${i}.png`;
        bigLookup.set(archivePath, { assetName: `img${i}.png`, stagedName: `load-${i}.png`, relPath: `load-${i}.png`, width: 0, height: 0, sizeBytes: 1 });
        children.push({ type: "chip", id: `c${i}`, archivePath, assetName: `img${i}.png`, sizeBytes: 1 });
      }
      if (i === 0) children.push(text(longText));
      blocks.push({ id: `b${i}`, type: "paragraph", children });
    }
    blocks.push({
      id: "bigtable",
      type: "table",
      rows: Array.from({ length: 30 }, (_, r) => Array.from({ length: 12 }, (_, c) => [text(`${r}-${c}`)])),
    });
    const doc = hydrateDocJson({ version: 3, title: "Grande", blocks }, bigLookup);
    expect(doc.blocks).toHaveLength(100);
    expect(listImageChips(doc.blocks)).toHaveLength(25);
    expect(doc.blocks[0].children.find((c) => c.type === "text").text).toHaveLength(longText.length);
    const table = doc.blocks[99];
    expect(table.rows).toHaveLength(30);
    expect(table.rows[0]).toHaveLength(12);
  });

  it("opens notes with a doc.json or meta.json version above 4 as read-only", () => {
    expect(isReadOnlyVersion({ version: 4 }, { version: 4 })).toBe(false);
    expect(isReadOnlyVersion({ version: 3 }, {})).toBe(false);
    expect(isReadOnlyVersion({}, {})).toBe(false);
    expect(isReadOnlyVersion({ version: 5 }, { version: 4 })).toBe(true);
    expect(isReadOnlyVersion({ version: 4 }, { version: 5 })).toBe(true);
    expect(isReadOnlyVersion(JSON.stringify({ version: 5 }), {})).toBe(true);
    expect(isReadOnlyVersion({ version: 4.5 }, { version: 4 })).toBe(true);
    expect(isReadOnlyVersion({ version: "v5" }, {})).toBe(true);
    expect(isReadOnlyVersion({ version: "4" }, {})).toBe(true);
    expect(isReadOnlyVersion({ version: -1 }, {})).toBe(true);
    expect(isReadOnlyVersion({ version: null }, {})).toBe(true);
    expect(isReadOnlyVersion({ version: 4 }, { version: 4.5 })).toBe(true);
  });

  it("keeps more than four associated files per chip and more than sixty per note", () => {
    const filesLookup = new Map();
    const chips = [];
    for (let i = 0; i < 16; i++) {
      const prefix = String(i + 1).padStart(2, "0");
      const main = `assets/${prefix}-main.png`;
      filesLookup.set(main, { assetName: `main${i}.png`, stagedName: `load-${i}.png`, relPath: `load-${i}.png`, width: 0, height: 0, sizeBytes: 1 });
      const files = [];
      for (let j = 0; j < 5; j++) {
        const filePath = `assets/${prefix}-f${j}.bin`;
        filesLookup.set(filePath, { assetName: `f${j}.bin`, stagedName: `load-${i}-${j}.bin`, relPath: `load-${i}-${j}.bin`, width: 0, height: 0, sizeBytes: 1 });
        files.push({ archivePath: filePath, assetName: `f${j}.bin` });
      }
      chips.push({ type: "chip", id: `c${i}`, archivePath: main, assetName: `main${i}.png`, sizeBytes: 1, files });
    }
    const doc = hydrateDocJson({ version: 3, title: "Sin tope", blocks: [{ id: "all", type: "paragraph", children: chips }] }, filesLookup);
    const kept = doc.blocks[0].children.filter((c) => c.type === "chip");
    expect(kept).toHaveLength(16);
    expect(kept[0].image.files).toHaveLength(5);
    const total = kept.reduce((n, c) => n + (c.image.files?.length ?? 0), 0);
    expect(total).toBe(80);
  });

  it("reports only the editing warning thresholds an action crosses", () => {
    const keys = (before, after) => thresholdWarnings(before, after).map((w) => w.key);
    expect(keys({ attachments: MAX_IMAGES }, { attachments: MAX_IMAGES + 1 })).toContain("attachments");
    expect(keys({ attachments: MAX_IMAGES + 1 }, { attachments: MAX_IMAGES + 2 })).toEqual([]);
    expect(keys({}, { file: { name: "clip.mp4", bytes: MAX_ASSET_BYTES + 1 } })).toContain("fileSize");
    expect(keys({}, { file: { name: "voz.mp3", bytes: MAX_AUDIO_BYTES + 1 } })).toContain("fileSize");
    expect(keys({}, { file: { name: "foto.png", bytes: MAX_IMAGE_BYTES + 1 } })).toContain("fileSize");
    expect(keys({}, { file: { name: "data.bin", bytes: MAX_ASSET_BYTES + 1 } })).toContain("fileSize");
    expect(keys({}, { file: { name: "data.bin", bytes: MAX_ASSET_BYTES } })).toEqual([]);
    expect(keys({ totalBytes: MAX_ARCHIVE_BYTES }, { totalBytes: MAX_ARCHIVE_BYTES + 1 })).toContain("noteSize");
    expect(keys({ blocks: MAX_BLOCKS }, { blocks: MAX_BLOCKS + 1 })).toContain("blocks");
    expect(keys({ blocks: MAX_BLOCKS + 1 }, { blocks: MAX_BLOCKS + 2 })).toEqual([]);
    expect(keys({ tableRows: MAX_TABLE_ROWS }, { tableRows: MAX_TABLE_ROWS + 1 })).toContain("tableRows");
    expect(keys({ tableCols: MAX_TABLE_COLS }, { tableCols: MAX_TABLE_COLS + 1 })).toContain("tableCols");
    expect(keys({ chars: MAX_TEXT_CHARS }, { chars: MAX_TEXT_CHARS + 1 })).toContain("chars");
    expect(keys({ chars: MAX_TEXT_CHARS + 1 }, { chars: MAX_TEXT_CHARS + 2 })).toEqual([]);
    expect(thresholdWarnings(
      { attachments: MAX_IMAGES, blocks: MAX_BLOCKS, tableRows: MAX_TABLE_ROWS, tableCols: MAX_TABLE_COLS, chars: MAX_TEXT_CHARS, totalBytes: MAX_ARCHIVE_BYTES, files: [{ name: "clip.mp4", bytes: MAX_ASSET_BYTES }] },
      { attachments: MAX_IMAGES, blocks: MAX_BLOCKS, tableRows: MAX_TABLE_ROWS, tableCols: MAX_TABLE_COLS, chars: MAX_TEXT_CHARS, totalBytes: MAX_ARCHIVE_BYTES, files: [{ name: "clip.mp4", bytes: MAX_ASSET_BYTES }] },
    )).toEqual([]);
  });

  it("keeps duplicate pasted chips and their files pointing to one archive copy", () => {
    const dupLookup = new Map([
      ["assets/07-shot.png", { assetName: "shot.png", stagedName: "load-01-shot.png", relPath: "load-01-shot.png", width: 0, height: 0, sizeBytes: 9 }],
      ["assets/07-data.json", { assetName: "data.json", stagedName: "load-02-data.json", relPath: "load-02-data.json", width: 0, height: 0, sizeBytes: 4 }],
    ]);
    const raw = { version: 3, title: "Dup", blocks: [{ id: "d1", type: "paragraph", children: [
      { type: "chip", id: "c1", archivePath: "assets/07-shot.png", assetName: "shot.png", sizeBytes: 9, files: [
        { archivePath: "assets/07-data.json", assetName: "data.json" },
      ] },
    ] }] };
    const root = document.createElement("div");
    renderBlocks(root, hydrateDocJson(raw, dupLookup).blocks, TOKEN);
    const block = root.firstElementChild;
    block.append(block.querySelector(".nchip").cloneNode(true));
    const back = blocksFromDom(root, { token: TOKEN });
    const firstJson = serializeDocJson({ title: "Dup", blocks: back });
    const chips = JSON.parse(firstJson).blocks[0].children.filter((c) => c.type === "chip");
    expect(chips).toHaveLength(2);
    expect(chips.map((c) => c.archivePath)).toEqual(["assets/01-shot.png", "assets/01-shot.png"]);
    expect(chips.map((c) => c.files?.[0]?.archivePath)).toEqual(["assets/01-data.json", "assets/01-data.json"]);

    const secondLookup = new Map([
      ["assets/01-shot.png", { assetName: "shot.png", stagedName: "load-01-shot.png", relPath: "load-01-shot.png", width: 0, height: 0, sizeBytes: 9 }],
      ["assets/01-data.json", { assetName: "data.json", stagedName: "load-02-data.json", relPath: "load-02-data.json", width: 0, height: 0, sizeBytes: 4 }],
    ]);
    const second = roundTrip(hydrateDocJson(JSON.parse(firstJson), secondLookup));
    const secondJson = serializeDocJson(second);
    expect(secondJson).toBe(firstJson);
    const plan = [...computeAssetPlan(second.blocks).values()];
    expect(new Set(plan.map((p) => p.main))).toEqual(new Set(["01-shot.png"]));
    expect(new Set(plan.flatMap((p) => p.files.map((f) => f.exportName)))).toEqual(new Set(["01-data.json"]));
  });

  it("drops repeated or chip-owned associated paths and ignores raw stagedName", () => {
    const dedupLookup = new Map([
      ["assets/01-a.png", { assetName: "a.png", stagedName: "load-a.png", relPath: "load-a.png", width: 0, height: 0, sizeBytes: 1 }],
      ["assets/02-b.png", { assetName: "b.png", stagedName: "load-b.png", relPath: "load-b.png", width: 0, height: 0, sizeBytes: 1 }],
      ["assets/01-f.bin", { assetName: "f.bin", stagedName: "load-f.bin", relPath: "load-f.bin", width: 0, height: 0, sizeBytes: 1 }],
      ["assets/02-g.bin", { assetName: "g.bin", stagedName: "load-g.bin", relPath: "load-g.bin", width: 0, height: 0, sizeBytes: 1 }],
    ]);
    const raw = { version: 3, title: "Dedup", blocks: [{ id: "d1", type: "paragraph", children: [
      { type: "chip", id: "a", archivePath: "assets/01-a.png", assetName: "a.png", files: [
        { archivePath: "assets/01-f.bin", assetName: "f.bin", stagedName: "evil" },
        { archivePath: "assets/01-f.bin", assetName: "f.bin" },
        { archivePath: "assets/02-b.png", assetName: "b.png" },
        { archivePath: "assets/missing.bin", assetName: "missing.bin", stagedName: "raw-only" },
      ] },
      { type: "chip", id: "b", archivePath: "assets/02-b.png", assetName: "b.png", files: [
        { archivePath: "assets/01-f.bin", assetName: "f.bin" },
        { archivePath: "assets/02-g.bin", assetName: "g.bin" },
      ] },
    ] }] };
    const doc = hydrateDocJson(raw, dedupLookup);
    const [a, b] = doc.blocks[0].children;
    expect(a.image.files).toHaveLength(2);
    expect(a.image.files[0].stagedName).toBe("load-f.bin");
    expect(a.image.files[1].archivePath).toBe("assets/missing.bin");
    expect("stagedName" in a.image.files[1]).toBe(false);
    expect(b.image.files).toHaveLength(2);
    expect(b.image.files.map((f) => f.archivePath)).toEqual(["assets/01-f.bin", "assets/02-g.bin"]);
  });

  it("keeps unstaged associated files with their original archivePath", () => {
    const missingLookup = new Map([
      ["assets/07-shot.png", { assetName: "shot.png", stagedName: "load-01-shot.png", relPath: "load-01-shot.png", width: 0, height: 0, sizeBytes: 1 }],
      ["assets/old-data.json", { assetName: "data.json", stagedName: "load-02-data.json", relPath: "load-02-data.json", width: 0, height: 0, sizeBytes: 2 }],
    ]);
    const raw = { version: 3, title: "Faltante", blocks: [{ id: "m1", type: "paragraph", children: [
      { type: "chip", id: "c1", archivePath: "assets/07-shot.png", assetName: "shot.png", files: [
        { archivePath: "assets/old-data.json", assetName: "data.json" },
        { archivePath: "assets/99-missing.bin", assetName: "missing.bin" },
      ] },
    ] }] };
    const back = roundTrip(hydrateDocJson(raw, missingLookup));
    const files = JSON.parse(serializeDocJson(back)).blocks[0].children[0].files;
    expect(files).toEqual([
      { archivePath: "assets/01-data.json", assetName: "data.json" },
      { archivePath: "assets/99-missing.bin", assetName: "missing.bin" },
    ]);
  });

  it("orders paste steps as confirm, record, insert and stops on cancel", () => {
    expect(planPaste({ needsConfirm: true, confirmed: true })).toEqual(["confirm", "record", "insert"]);
    expect(planPaste({ needsConfirm: false })).toEqual(["record", "insert"]);
    expect(planPaste({ needsConfirm: true, confirmed: false })).toEqual(["confirm"]);
  });

  it("filters chip extras and lets known chip keys win when serializing", () => {
    const evilExtra = {
      type: "evil", id: "evil", archivePath: "assets/evil.png", assetName: "evil.png",
      files: [{ archivePath: "assets/evil.bin", assetName: "evil.bin" }], future: "kept",
    };
    const direct = makeImageChip({ assetName: "shot.png", stagedName: "load-01-shot.png", width: 10, height: 10, sizeBytes: 2, extra: evilExtra });
    const outDirect = JSON.parse(serializeDocJson({ title: "X", blocks: [{ id: "b2", type: "paragraph", children: [direct] }] })).blocks[0].children[0];
    expect(outDirect).toMatchObject({ type: "chip", id: direct.id, archivePath: "assets/01-shot.png", assetName: "shot.png", future: "kept" });
    expect(outDirect.files).toBeUndefined();

    const root = document.createElement("div");
    renderBlocks(root, [{ id: "b1", type: "paragraph", children: [direct] }], TOKEN);
    expect(root.querySelector(".nchip").dataset.extra).toContain("archivePath");
    const back = blocksFromDom(root, { token: TOKEN });
    expect(back[0].children[0].image.extra).toEqual({ future: "kept" });
    const outDom = JSON.parse(serializeDocJson({ title: "X", blocks: back })).blocks[0].children[0];
    expect(outDom).toMatchObject({ type: "chip", id: direct.id, archivePath: "assets/01-shot.png", assetName: "shot.png", future: "kept" });
    expect(outDom.files).toBeUndefined();
  });

  it("keeps its limits aligned with crates/capy-note/src/archive.rs", () => {
    const source = readFileSync(join(import.meta.dirname, "../../../crates/capy-note/src/archive.rs"), "utf8");
    const rustU64 = (name) => {
      const match = new RegExp(`pub const ${name}: u64 = ([^;]+);`).exec(source);
      expect(match, name).not.toBeNull();
      return match[1].replace(/_/g, "").split("*").reduce((acc, part) => acc * Number(part.trim()), 1);
    };
    expect(MAX_ARCHIVE_BYTES).toBe(rustU64("MAX_ARCHIVE_BYTES"));
    expect(MAX_UNCOMPRESSED_BYTES).toBe(rustU64("MAX_UNCOMPRESSED_BYTES"));
    expect(MAX_IMAGE_BYTES).toBe(rustU64("MAX_IMAGE_BYTES"));
    expect(MAX_AUDIO_BYTES).toBe(rustU64("MAX_AUDIO_BYTES"));
    expect(MAX_ASSET_BYTES).toBe(rustU64("MAX_ASSET_BYTES"));
    expect(MAX_DOC_JSON_VERSION).toBe(rustU64("MAX_DOC_VERSION"));
    expect(MAX_COMPRESSION_RATIO).toBe(rustU64("MAX_COMPRESSION_RATIO"));
    const maxAssets = Number(/pub const MAX_ASSETS: usize = (\d+);/.exec(source)?.[1]);
    expect(MAX_IMAGES).toBe(maxAssets);
  });
});
