import { readFileSync } from "node:fs";
import { join } from "node:path";
import { beforeAll, expect, it, vi } from "vitest";
import { initCore, open, parseMarkdownToBlocks, serializeDocJson } from "carpinote-editor";
import { createAnswerHost, noteOf } from "@/questions/answerHost.js";

const TEXT = "Use **SQLite**:\n\n```\nselect 1;\n```";
const host = (draft = "") => {
  const calls = { onDraft: vi.fn(), onNotice: vi.fn() };
  return { ...calls, host: createAnswerHost({ draft, ...calls }) };
};
const wasmBytes = readFileSync(join(import.meta.dirname, "../../../../capynote/packages/core-wasm/pkg/carpinote_core_wasm_bg.wasm"));
beforeAll(async () => { await initCore(wasmBytes); });

it("opens the draft of the panel as a note, so the editor does not take the keyboard", async () => {
  const { bytes, path } = await host(TEXT).host.bytes.openFile();
  expect([path, open(bytes).markdown.trim()]).toEqual(["answer.carpi", TEXT]);
  expect(open((await host().host.bytes.openFile()).bytes).markdown.trim()).toBe("");
});

it("gives every edit as Markdown and keeps the draft when the editor clears its own", async () => {
  const { host: target, onDraft } = host();
  await target.drafts.write(JSON.stringify({ docJson: serializeDocJson({ title: "", blocks: parseMarkdownToBlocks(TEXT) }) }));
  await target.drafts.write(null);
  expect(onDraft.mock.calls.map(([text]) => text.trim())).toEqual([TEXT]);
});

it("gives the last edits when it is flushed, without saying that a note was saved", async () => {
  const { host: target, onDraft, onNotice } = host();
  await target.flush(async () => {
    await target.bytes.saveFile({ bytes: noteOf("last words") });
    target.system.notice("saved");
  });
  expect(onDraft.mock.calls.map(([text]) => text.trim())).toEqual(["last words"]);
  expect(onNotice).not.toHaveBeenCalled();
  target.system.notice("other");
  expect(onNotice).toHaveBeenCalledWith("other");
});

it("refuses images", async () => {
  const { host: target, onNotice } = host();
  await expect(target.bytes.stageAsset({ name: "a.png" })).rejects.toThrow(/imágenes/);
  expect(await target.bytes.pickFile()).toEqual([]);
  expect(onNotice).toHaveBeenCalledTimes(1);
});
