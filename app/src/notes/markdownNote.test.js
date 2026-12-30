// @vitest-environment happy-dom
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { hydrateDocJson, initCore } from "carpinote-editor";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { invoke } from "@/lib/ipc.js";
import { notePayload, splitDiagrams, writeMarkdownNote } from "@/notes/markdownNote.js";

vi.mock("@/lib/ipc.js", () => ({ invoke: vi.fn(async () => null) }));
vi.mock("carpinote-editor/mermaid", () => ({ diagramImage: vi.fn() }));

const wasmBytes = readFileSync(join(import.meta.dirname, "../../../../capynote/packages/core-wasm/pkg/carpinote_core_wasm_bg.wasm"));
beforeAll(async () => { await initCore(wasmBytes); });

const diagram = "```mermaid\nflowchart LR\n  a --> b\n```";
const draw = async (code) => ({
  stagedName: `s-${code.length}.svg`, assetName: "diagrama.svg", sizeBytes: 9, width: 10, height: 5,
  files: [{ archivePath: "assets/diagrama.md", assetName: "diagrama.md", stagedName: `s-${code.length}.md`, role: "source" }],
  extra: { diagram: { kind: "mermaid", version: 1, code } },
});

describe("a note from Markdown", () => {
  it("separates the diagrams and leaves the ones inside other fences", () => {
    expect(splitDiagrams(`# A\n\n${diagram}\n\nend`)).toEqual([{ text: "# A\n" }, { code: "flowchart LR\n  a --> b" }, { text: "\nend" }]);
    const quoted = `\`\`\`\`md\n${diagram}\n\`\`\`\``;
    expect(splitDiagrams(quoted)).toEqual([{ text: quoted }]);
    expect(splitDiagrams("```mermaid\npie")).toEqual([{ code: "pie" }]);
  });

  it("holds each diagram as an image with its code, and names every file it needs", async () => {
    const note = await notePayload("Flow", `# A\n\n${diagram}\n\n- one\n\n\`\`\`mermaid\npie\n\`\`\``, draw);
    const { blocks } = JSON.parse(note.docJson);
    expect(blocks.map((b) => b.type)).toEqual(["heading", "paragraph", "bullet", "paragraph"]);
    expect(blocks[1].children[0]).toMatchObject({ type: "chip", diagram: { kind: "mermaid", code: "flowchart LR\n  a --> b" } });
    expect(note.assets).toEqual([
      { stagedName: "s-22.svg", exportName: "01-diagrama.svg" }, { stagedName: "s-22.md", exportName: expect.stringMatching(/^01-/) },
      { stagedName: "s-3.svg", exportName: "02-diagrama.svg" }, { stagedName: "s-3.md", exportName: expect.stringMatching(/^02-/) },
    ]);
    expect(note.markdown).toContain("```mermaid\nflowchart LR");
    expect(hydrateDocJson(note.docJson, new Map()).blocks).toHaveLength(4);
  });

  it("says which diagram is wrong", async () => {
    await expect(notePayload("Flow", diagram, async () => { throw new Error("Parse error on line 2"); })).rejects.toThrow("diagram 1 is not valid Mermaid: Parse error on line 2");
  });

  it("is opened before it is saved, so a note without diagrams has a place to be made in", async () => {
    await writeMarkdownNote({ path: "/n/A.carpi", title: "A", markdown: "text" });
    expect(invoke.mock.calls.map(([name]) => name)).toEqual(["note_open", "note_save", "note_close"]);
    expect(new Set(invoke.mock.calls.map(([, args]) => args.token)).size).toBe(1);
  });
});
