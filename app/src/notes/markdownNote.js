// Turns Markdown into a note whose ```mermaid blocks are diagrams, as if they were drawn in the editor.
import { initCore, parseMarkdownToBlocks, serializeDocJson, serializeToMarkdown } from "carpinote-editor";
import { invoke } from "@/lib/ipc.js";

const FENCE = /^\s*(`{3,}|~{3,})\s*(\S*)/;

/** Markdown → `{ text }` and `{ code }` parts, in order. A mermaid block inside another fence is text. */
export function splitDiagrams(markdown) {
  const parts = [];
  let lines = [];
  let fence = null;
  const push = (part) => {
    if (part.code !== undefined || part.text.trim()) parts.push(part);
    lines = [];
  };
  for (const line of markdown.split("\n")) {
    const [, mark, language] = FENCE.exec(line) ?? [];
    if (!fence && mark) {
      fence = { mark, isDiagram: language.toLowerCase() === "mermaid" };
      if (fence.isDiagram) push({ text: lines.join("\n") });
      else lines.push(line);
    } else if (fence && mark?.startsWith(fence.mark) && !language) {
      if (fence.isDiagram) push({ code: lines.join("\n") });
      else lines.push(line);
      fence = null;
    } else {
      lines.push(line);
    }
  }
  push(fence?.isDiagram ? { code: lines.join("\n") } : { text: lines.join("\n") });
  return parts;
}

function chipBlock(image) {
  const chip = { type: "chip", id: crypto.randomUUID(), text: "", image: { caption: "", media: "image", ...image } };
  return { id: crypto.randomUUID(), type: "paragraph", children: [chip] };
}

/** Staged files with the names the document gives them; its images are those of `images`, in order. */
function assetsOf(docJson, images) {
  const chips = JSON.parse(docJson).blocks.flatMap((block) => block.children ?? []).filter((node) => node.type === "chip");
  const nameIn = ({ archivePath }) => archivePath.replace(/^assets\//, "");
  return chips.flatMap((chip, i) => [
    { stagedName: images[i].stagedName, exportName: nameIn(chip) },
    ...chip.files.map((file, f) => ({ stagedName: images[i].files[f].stagedName, exportName: nameIn(file) })),
  ]);
}

/** What `note_save` writes. `drawDiagram(code)` returns the staged image of a diagram. */
export async function notePayload(title, markdown, drawDiagram) {
  const images = [];
  const blocks = [];
  for (const { text, code } of splitDiagrams(markdown)) {
    if (code === undefined) {
      blocks.push(...parseMarkdownToBlocks(text));
      continue;
    }
    images.push(await drawDiagram(code).catch((error) => {
      throw new Error(`diagram ${images.length + 1} is not valid Mermaid: ${String(error?.message ?? error).slice(0, 400)}`);
    }));
    blocks.push(chipBlock(images.at(-1)));
  }
  const docJson = serializeDocJson({ title, blocks });
  return { title, markdown: serializeToMarkdown({ title, blocks }), docJson, meta: "{}", assets: assetsOf(docJson, images), trailers: [] };
}

/** Writes the note at `path`, a new empty one. */
export async function writeMarkdownNote({ path, title, markdown }) {
  const token = `agent-${crypto.randomUUID()}`;
  await initCore();
  const { diagramImage } = await import("carpinote-editor/mermaid");
  const stageFile = async ({ name, blob }) => invoke("note_stage_bytes", new Uint8Array(await blob.arrayBuffer()), { headers: { token, name } });
  const drawDiagram = (code) => diagramImage(code, { element: document.documentElement, stageFile, confirmFiles: async () => true });
  try {
    await invoke("note_open", { token, path, host: null });
    await invoke("note_save", { token, path, payload: await notePayload(title, markdown, drawDiagram), host: null });
  } finally {
    invoke("note_close", { token }).catch(() => {});
  }
}
