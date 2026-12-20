// @vitest-environment happy-dom
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  isTauriRuntime: vi.fn(() => false),
  openDialog: vi.fn(),
  saveDialog: vi.fn(),
  readText: vi.fn(),
  writeText: vi.fn(),
  readImage: vi.fn(),
}));

vi.mock("@/lib/ipc.js", () => ({
  invoke: mocks.invoke,
  isTauriRuntime: mocks.isTauriRuntime,
}));
vi.mock("@/lib/window.js", () => ({
  openDialog: mocks.openDialog,
  saveDialog: mocks.saveDialog,
}));
vi.mock("@/lib/clipboard.js", () => ({
  readText: mocks.readText,
  writeText: mocks.writeText,
  readImage: mocks.readImage,
}));

import { assetBytes, hydrateDocJson, initCore, open as coreOpen, pack } from "capynote-editor";
import { createCapyHost } from "@/notes/capyHost.js";
import { setLang, t } from "@/lib/i18n.js";

const wasmBytes = readFileSync(join(import.meta.dirname, "../../../../capynote/packages/core-wasm/pkg/capynote_core_wasm_bg.wasm"));
const TOKEN = "p1";
const STAGE_DIR = "/state/capy/notes/p1";
const RAW_DOC = {
  version: 3,
  title: "Prueba",
  blocks: [{
    id: "b1",
    type: "paragraph",
    children: [
      { type: "text", text: "Hola " },
      { type: "chip", id: "c1", archivePath: "assets/01-a.png", assetName: "a.png", caption: "cap", width: 10, height: 10, sizeBytes: 1 },
    ],
  }],
};
let hydratedDoc;

beforeAll(async () => {
  await initCore(wasmBytes);
  hydratedDoc = hydrateDocJson(RAW_DOC, new Map([["assets/01-a.png", { assetName: "a.png", stagedName: "staged-a", relPath: "staged-a", width: 10, height: 10, sizeBytes: 1 }]]));
});

beforeEach(() => {
  vi.clearAllMocks();
  mocks.isTauriRuntime.mockReturnValue(false);
  mocks.readImage.mockRejectedValue(new Error("no clipboard image"));
  mocks.readText.mockResolvedValue("");
  mocks.writeText.mockResolvedValue(undefined);
});

afterEach(() => {
  setLang("es");
});

function bytesOf(value) {
  return value instanceof Uint8Array ? value : new Uint8Array(value);
}

function makeArchive({
  title = "Prueba",
  version = 3,
  markdown = "# Prueba\n",
  docJson = JSON.stringify({ version, title, blocks: [{ id: "b1", type: "paragraph", children: [{ type: "text", text: "Hola" }] }] }),
  meta = JSON.stringify({ version, title }),
  assets = [],
  sourceVersion = version,
  clockMs = 1700000000000,
} = {}) {
  return pack(
    {
      markdown,
      docJson,
      meta,
      title,
      sourceVersion,
      clockMs,
      assets: assets.map((asset) => ({ exportName: asset.exportName })),
    },
    assets.map((asset) => asset.bytes),
  );
}

function rustStatus(overrides = {}) {
  return {
    current: "h1",
    undo: null,
    redo: null,
    total: 1,
    commits: [{ hash: "h1", at: 1700000000000, message: "Editar" }],
    ...overrides,
  };
}

function mockInvoke(handlers) {
  mocks.invoke.mockImplementation(async (cmd, args, options) => {
    const handler = handlers[cmd];
    if (!handler) throw new Error(`unexpected invoke: ${cmd}`);
    return handler(args, options);
  });
}

function callsOf(cmd) {
  return mocks.invoke.mock.calls.filter(([name]) => name === cmd).map(([, args, options]) => ({ args, options }));
}

describe("capyHost open", () => {
  it("opens an existing note via note_open and reads its archive bytes", async () => {
    const archive = makeArchive({ title: "Nota", meta: JSON.stringify({ version: 3, title: "Nota", custom: 1 }) });
    mockInvoke({
      note_open: () => ({
        stageDir: STAGE_DIR,
        contents: {
          title: "Nota",
          docJson: JSON.stringify({ version: 3, title: "Nota", blocks: [] }),
          markdown: "# Nota\n",
          meta: JSON.stringify({ version: 3, title: "Nota", custom: 1 }),
          assets: [],
          sourceVersion: 3,
          hasHistory: false,
        },
        draft: null,
        sourceVersion: 3,
        history: true,
        historyError: null,
      }),
      file_bytes: () => archive.buffer.slice(archive.byteOffset, archive.byteOffset + archive.byteLength),
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/nota.capynote" });
    const file = await host.bytes.openFile();
    expect(file.path).toBe("/notes/nota.capynote");
    expect(file.bytes).toBeInstanceOf(Uint8Array);
    expect(coreOpen(file.bytes).title).toBe("Nota");
    expect(callsOf("note_open")[0].args).toEqual({ token: TOKEN, path: "/notes/nota.capynote", host: null });
    expect(callsOf("file_bytes")[0].args).toEqual({ path: "/notes/nota.capynote", host: null });
  });

  it("returns null for a new untitled note", async () => {
    mockInvoke({
      note_open: () => ({ stageDir: STAGE_DIR, contents: null, draft: null, sourceVersion: 3, history: true, historyError: null }),
    });
    const host = createCapyHost({ token: TOKEN, path: "" });
    await expect(host.bytes.openFile()).resolves.toBeNull();
    expect(callsOf("note_open")[0].args.path).toBe("");
  });

  it("restores a draft as a readable archive and marks the panel dirty", async () => {
    const stagedBytes = new Uint8Array([9, 8, 7, 6]);
    const docJson = JSON.stringify({
      version: 3,
      title: "Borrador",
      blocks: [{
        id: "b1",
        type: "paragraph",
        children: [
          { type: "text", text: "Hola" },
          { type: "chip", id: "c1", archivePath: "assets/01-foto.png", assetName: "foto.png", caption: "Foto", width: 10, height: 10, sizeBytes: 4 },
        ],
      }],
    });
    const draft = JSON.stringify({
      path: "/notes/borrador.capynote",
      markdown: "Hola ![Foto](assets/01-foto.png)\n",
      docJson,
      title: "Borrador",
      meta: JSON.stringify({ version: 3, title: "Borrador", custom: 1 }),
      sourceVersion: 3,
      assets: [{ name: "01-foto.png", stagedName: "staged-foto.png" }],
    });
    mockInvoke({
      note_open: () => ({ stageDir: STAGE_DIR, contents: null, draft, sourceVersion: 3, history: true, historyError: null }),
      file_bytes: ({ path }) => {
        expect(path).toBe(`${STAGE_DIR}/assets/staged-foto.png`);
        return stagedBytes.buffer;
      },
    });
    const onDirty = vi.fn();
    const host = createCapyHost({ token: TOKEN, path: "/notes/borrador.capynote", onDirty });
    const file = await host.bytes.openFile();
    expect(onDirty).toHaveBeenCalledWith(true);
    const opened = coreOpen(file.bytes);
    expect(opened.title).toBe("Borrador");
    expect(opened.markdown).toBe("Hola ![Foto](assets/01-foto.png)\n");
    expect(opened.assets).toHaveLength(1);
    expect(assetBytes(file.bytes, opened.assets[0].index)).toEqual(stagedBytes);
    expect(JSON.parse(opened.meta).custom).toBe(1);
  });

  it("restores a draft written by the previous capy editor", async () => {
    const oldDoc = {
      title: "Viejo",
      blocks: [{ id: "b1", type: "paragraph", children: [{ type: "text", text: "Texto", bold: false, italic: false, underline: false, strike: false, code: false, link: null }] }],
    };
    const draft = JSON.stringify({ path: "", doc: oldDoc, meta: { version: 3, title: "Viejo" }, title: "Viejo", savedJson: "{}" });
    mockInvoke({
      note_open: () => ({ stageDir: STAGE_DIR, contents: null, draft, sourceVersion: 3, history: true, historyError: null }),
    });
    const host = createCapyHost({ token: TOKEN, path: "" });
    const file = await host.bytes.openFile();
    expect(file.path).toBeNull();
    expect(coreOpen(file.bytes).markdown).toBe("Texto\n");
  });
});

describe("capyHost save", () => {
  it("saves a packed archive through note_save with its version and staged assets", async () => {
    const asset = { exportName: "01-foto.png", bytes: new Uint8Array([1, 2, 3]) };
    const archive = makeArchive({
      title: "Guardar",
      version: 3,
      markdown: "# Guardar\n",
      docJson: JSON.stringify({
        version: 3,
        title: "Guardar",
        blocks: [{ id: "b1", type: "paragraph", children: [{ type: "chip", id: "c1", archivePath: "assets/01-foto.png", assetName: "foto.png", sizeBytes: 3 }] }],
      }),
      meta: JSON.stringify({ version: 3, title: "Guardar", custom: 1 }),
      assets: [asset],
    });
    mockInvoke({
      note_stage_bytes: () => ({ stagedName: "staged-1-01-foto.png", sizeBytes: 3 }),
      note_save: () => rustStatus(),
      note_discard_staged: () => undefined,
    });
    const onDirty = vi.fn();
    const onSaveSettled = vi.fn();
    const host = createCapyHost({ token: TOKEN, path: "/notes/guardar.capynote", onDirty, onSaveSettled });
    const saved = await host.bytes.saveFile({ path: "/notes/guardar.capynote", bytes: archive });
    expect(saved).toEqual({ path: "/notes/guardar.capynote" });
    expect(onDirty).toHaveBeenCalledWith(false);
    expect(onSaveSettled).toHaveBeenCalledWith(true);

    const stagedCall = callsOf("note_stage_bytes")[0];
    expect(Array.from(stagedCall.args)).toEqual([1, 2, 3]);
    expect(stagedCall.options).toEqual({ headers: { token: TOKEN, name: "01-foto.png" } });

    const saveCall = callsOf("note_save")[0].args;
    expect(saveCall.token).toBe(TOKEN);
    expect(saveCall.path).toBe("/notes/guardar.capynote");
    expect(saveCall.host).toBeNull();
    expect(saveCall.payload.markdown).toBe("# Guardar\n");
    expect(saveCall.payload.title).toBe("Guardar");
    expect(JSON.parse(saveCall.payload.meta)).toMatchObject({ version: 3, title: "Guardar", custom: 1 });
    expect(JSON.parse(saveCall.payload.docJson).version).toBe(3);
    expect(saveCall.payload.assets).toEqual([{ stagedName: "staged-1-01-foto.png", exportName: "01-foto.png" }]);
    expect(callsOf("note_discard_staged")[0].args).toEqual({ token: TOKEN, names: ["staged-1-01-foto.png"] });
  });

  it("asks where to save an untitled note and updates the panel path", async () => {
    const archive = makeArchive({ title: "Nueva" });
    mocks.saveDialog.mockResolvedValue("/ws/nueva");
    mockInvoke({
      note_save: () => rustStatus(),
    });
    const onPath = vi.fn();
    const onDirty = vi.fn();
    const onSaveSettled = vi.fn();
    const host = createCapyHost({ token: TOKEN, path: "", defaultDir: "/ws", onPath, onDirty, onSaveSettled });
    const saved = await host.bytes.saveFile({ path: "nueva.capynote", bytes: archive });
    expect(mocks.saveDialog).toHaveBeenCalledWith({
      title: t("Guardar nota"),
      defaultPath: "/ws/nueva.capynote",
      filters: [{ name: t("Nota de capy"), extensions: ["capynote"] }],
    });
    expect(callsOf("note_save")[0].args.path).toBe("/ws/nueva.capynote");
    expect(saved).toEqual({ path: "/ws/nueva.capynote" });
    expect(onPath).toHaveBeenCalledWith("/ws/nueva.capynote");
    expect(onDirty).toHaveBeenCalledWith(false);
    expect(onSaveSettled).toHaveBeenCalledWith(true);
  });

  it("aborts saving an untitled note when the dialog is cancelled", async () => {
    const archive = makeArchive({ title: "Nueva" });
    mocks.saveDialog.mockResolvedValue(null);
    mockInvoke({ note_save: () => rustStatus() });
    const onSaveSettled = vi.fn();
    const onDirty = vi.fn();
    const host = createCapyHost({ token: TOKEN, path: "", onSaveSettled, onDirty });
    await expect(host.bytes.saveFile({ path: "nueva.capynote", bytes: archive })).rejects.toThrow("se canceló el guardado");
    expect(callsOf("note_save")).toHaveLength(0);
    expect(onSaveSettled).toHaveBeenCalledWith(false);
    expect(onDirty).not.toHaveBeenCalledWith(false);
  });

  it("surfaces note_save errors and settles the save", async () => {
    const archive = makeArchive({ title: "Futura" });
    mockInvoke({ note_save: () => Promise.reject(new Error("versión más nueva")) });
    const onSaveSettled = vi.fn();
    const onDirty = vi.fn();
    const host = createCapyHost({ token: TOKEN, path: "/notes/futura.capynote", onSaveSettled, onDirty });
    await expect(host.bytes.saveFile({ path: "/notes/futura.capynote", bytes: archive })).rejects.toThrow("versión más nueva");
    expect(onSaveSettled).toHaveBeenCalledWith(false);
    expect(onDirty).not.toHaveBeenCalledWith(false);
  });
});

describe("capyHost staging", () => {
  it("stages bytes and blobs through note_stage_bytes and reads them back with file_bytes", async () => {
    const archive = makeArchive({ title: "Staging" });
    mockInvoke({
      note_open: () => ({ stageDir: STAGE_DIR, contents: { title: "Staging", docJson: "{}", markdown: "", meta: "{}", assets: [], sourceVersion: 3, hasHistory: false }, draft: null, sourceVersion: 3, history: true, historyError: null }),
      file_bytes: ({ path }) => {
        if (path === "/notes/staging.capynote") return archive.buffer.slice(archive.byteOffset, archive.byteOffset + archive.byteLength);
        if (path === `${STAGE_DIR}/assets/staged-1.png`) return new Uint8Array([5, 6]).buffer;
        throw new Error(`unexpected path ${path}`);
      },
      note_stage_bytes: (_body, options) => ({
        stagedName: options.headers.name === "staged-1.png" ? "staged-1.png" : "staged-2.png",
        sizeBytes: _body.byteLength,
      }),
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/staging.capynote" });
    await host.bytes.openFile();
    const first = await host.bytes.stageAsset({ name: "staged-1.png", bytes: new Uint8Array([1, 2, 3]) });
    expect(first).toEqual({ stagedName: "staged-1.png", sizeBytes: 3 });
    const second = await host.bytes.stageAsset({ name: "clipboard.png", blob: new Blob([new Uint8Array([7, 8])], { type: "image/png" }) });
    expect(second).toEqual({ stagedName: "staged-2.png", sizeBytes: 2 });
    const stageCalls = callsOf("note_stage_bytes");
    expect(Array.from(stageCalls[0].args)).toEqual([1, 2, 3]);
    expect(stageCalls[0].options).toEqual({ headers: { token: TOKEN, name: "staged-1.png" } });
    expect(Array.from(stageCalls[1].args)).toEqual([7, 8]);
    expect(await host.bytes.readAsset("staged-1.png")).toEqual(new Uint8Array([5, 6]));
    expect(callsOf("file_bytes").at(-1).args).toEqual({ path: `${STAGE_DIR}/assets/staged-1.png` });
  });

  it("picks files with the native dialog and reads their bytes", async () => {
    mocks.openDialog.mockResolvedValue(["/tmp/uno.png", "/tmp/dos.mp4"]);
    mockInvoke({
      file_bytes: ({ path }) => (path.endsWith("uno.png") ? new Uint8Array([1]).buffer : new Uint8Array([2, 3]).buffer),
    });
    const host = createCapyHost({ token: TOKEN });
    const options = { multiple: true, title: "Insertar", filters: [{ name: "Imágenes", extensions: ["png"] }] };
    const files = await host.bytes.pickFile(options);
    expect(mocks.openDialog).toHaveBeenCalledWith({ multiple: true, title: "Insertar", filters: options.filters });
    expect(files).toEqual([
      { name: "uno.png", bytes: new Uint8Array([1]) },
      { name: "dos.mp4", bytes: new Uint8Array([2, 3]) },
    ]);
    mocks.openDialog.mockResolvedValue(null);
    expect(await host.bytes.pickFile(options)).toEqual([]);
  });
});

describe("capyHost history", () => {
  it("normalizes note_history status", async () => {
    mockInvoke({ note_history: () => rustStatus() });
    const host = createCapyHost({ token: TOKEN, path: "/notes/a.capynote" });
    await expect(host.history.status()).resolves.toEqual({
      current: "h1",
      undo: null,
      redo: null,
      total: 1,
      commits: [{ id: "h1", message: "Editar", time: 1700000000000, trailers: [] }],
    });
    expect(callsOf("note_history")[0].args).toEqual({ token: TOKEN });
  });

  it("checkpoints through note_checkpoint and keeps the draft on staging", async () => {
    const archive = makeArchive({ title: "Historial" });
    mockInvoke({
      note_open: () => ({
        stageDir: STAGE_DIR,
        contents: { title: "Historial", docJson: "{}", markdown: "", meta: JSON.stringify({ version: 3, title: "Historial", custom: 1 }), assets: [], sourceVersion: 3, hasHistory: false },
        draft: null,
        sourceVersion: 3,
        history: true,
        historyError: null,
      }),
      file_bytes: () => archive.buffer.slice(archive.byteOffset, archive.byteOffset + archive.byteLength),
      note_stage_bytes: (_body, options) => ({ stagedName: `staged-${options.headers.name}`, sizeBytes: _body.byteLength }),
      note_draft: () => undefined,
      note_discard_staged: () => undefined,
      note_checkpoint: () => rustStatus({ total: 2 }),
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/historial.capynote" });
    await host.bytes.openFile();
    const status = await host.history.checkpoint({
      markdown: "# Historial\n",
      docJson: JSON.stringify({ version: 3, title: "Historial", blocks: [] }),
      title: "Historial",
      message: "Formato",
      clockMs: 1700000001000,
      assets: [{ name: "01-a.png", bytes: new Uint8Array([4, 4]) }],
    });
    expect(status.total).toBe(2);
    expect(status.commits[0]).toMatchObject({ id: "h1", message: "Editar", time: 1700000000000 });
    const checkpointCall = callsOf("note_checkpoint")[0].args;
    expect(checkpointCall.token).toBe(TOKEN);
    expect(checkpointCall.message).toBe("Formato");
    expect(checkpointCall.payload).toMatchObject({
      markdown: "# Historial\n",
      title: "Historial",
      assets: [{ stagedName: "staged-01-a.png", exportName: "01-a.png" }],
    });
    expect(JSON.parse(checkpointCall.payload.meta)).toMatchObject({ version: 3, custom: 1 });
    const draft = JSON.parse(callsOf("note_draft")[0].args.draft);
    expect(draft).toMatchObject({
      path: "/notes/historial.capynote",
      markdown: "# Historial\n",
      title: "Historial",
      sourceVersion: 3,
      assets: [{ name: "01-a.png", stagedName: "staged-01-a.png" }],
    });
  });

  it("jumps to a checkpoint and returns its assets from staging", async () => {
    const archive = makeArchive({ title: "Salto" });
    mockInvoke({
      note_open: () => ({ stageDir: STAGE_DIR, contents: { title: "Salto", docJson: "{}", markdown: "", meta: "{}", assets: [], sourceVersion: 3, hasHistory: false }, draft: null, sourceVersion: 3, history: true, historyError: null }),
      file_bytes: ({ path }) => {
        if (path === "/notes/salto.capynote") return archive.buffer.slice(archive.byteOffset, archive.byteOffset + archive.byteLength);
        if (path === `${STAGE_DIR}/assets/hist-abc-01-a.png`) return new Uint8Array([7, 7]).buffer;
        throw new Error(`unexpected path ${path}`);
      },
      note_jump: () => ({
        title: "Vieja",
        docJson: JSON.stringify({ version: 3, title: "Vieja", blocks: [] }),
        markdown: "Vieja\n",
        meta: JSON.stringify({ version: 3, title: "Vieja" }),
        assets: [{ archivePath: "assets/01-a.png", assetName: "01-a.png", stagedName: "hist-abc-01-a.png", sizeBytes: 2 }],
        sourceVersion: 3,
        hasHistory: true,
      }),
    });
    const onDirty = vi.fn();
    const host = createCapyHost({ token: TOKEN, path: "/notes/salto.capynote", onDirty });
    await host.bytes.openFile();
    const jumped = await host.history.jump("old-hash");
    expect(callsOf("note_jump")[0].args).toEqual({ token: TOKEN, hash: "old-hash" });
    expect(jumped.markdown).toBe("Vieja\n");
    expect(jumped.title).toBe("Vieja");
    expect(jumped.sourceVersion).toBe(3);
    expect(jumped.assets).toEqual([{ name: "01-a.png", bytes: new Uint8Array([7, 7]) }]);
    expect(onDirty).toHaveBeenCalledWith(true);
  });

  it("surfaces historyError from note_open and from note_history failures", async () => {
    const archive = makeArchive({ title: "Rota" });
    mockInvoke({
      note_open: () => ({
        stageDir: STAGE_DIR,
        contents: { title: "Rota", docJson: "{}", markdown: "", meta: "{}", assets: [], sourceVersion: 3, hasHistory: true },
        draft: null,
        sourceVersion: 3,
        history: true,
        historyError: "historial inválido",
      }),
      file_bytes: () => archive.buffer.slice(archive.byteOffset, archive.byteOffset + archive.byteLength),
      note_history: () => rustStatus(),
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/rota.capynote" });
    await host.bytes.openFile();
    await expect(host.history.status()).rejects.toThrow("historial inválido");
    expect(callsOf("note_history")).toHaveLength(0);
    await expect(host.history.checkpoint({ markdown: "", docJson: "", title: "", assets: [] })).rejects.toThrow("historial inválido");

    mockInvoke({ note_history: () => Promise.reject(new Error("bundle corrupto")) });
    const second = createCapyHost({ token: TOKEN, path: "/notes/rota.capynote" });
    await expect(second.history.status()).rejects.toThrow("bundle corrupto");
    await expect(second.history.status()).rejects.toThrow("bundle corrupto");
    expect(callsOf("note_history")).toHaveLength(1);
  });
});

describe("capyHost actions and system", () => {
  it("offers Exportar prompt and Pegar en la terminal de un agente", async () => {
    const onNotice = vi.fn();
    const onSendToAgent = vi.fn();
    mockInvoke({
      note_export_prompt: () => ({ mdPath: "/tmp/prompt.md", markdown: "Hola ![cap](/tmp/assets/01-a.png)\n", dir: "/tmp" }),
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/a.capynote", onNotice, onSendToAgent });
    expect(host.actions.map((action) => action.label)).toEqual(["Exportar prompt", "Pegar en la terminal de un agente"]);
    const context = { host, getDoc: () => hydratedDoc, getMarkdown: () => "", save: vi.fn(), notice: vi.fn() };

    await host.actions[0].run(context);
    const exportCall = callsOf("note_export_prompt")[0].args;
    expect(exportCall).toEqual({
      token: TOKEN,
      slug: "prueba",
      markdown: "Hola ![cap]({{ASSETS}}/01-a.png)\n",
      assets: [{ stagedName: "staged-a", exportName: "01-a.png" }],
      host: null,
    });
    expect(mocks.writeText).toHaveBeenCalledWith("/tmp/prompt.md");
    expect(onNotice).toHaveBeenCalledWith("Ruta copiada: /tmp/prompt.md");

    await host.actions[1].run(context);
    expect(onSendToAgent).toHaveBeenCalledWith("Hola ![cap](/tmp/assets/01-a.png)\n");
  });

  it("reports export errors and missing agent terminals", async () => {
    const onNotice = vi.fn();
    mockInvoke({ note_export_prompt: () => Promise.reject(new Error("sin espacio")) });
    const host = createCapyHost({ token: TOKEN, path: "/notes/a.capynote", onNotice });
    const context = { host, getDoc: () => hydratedDoc, getMarkdown: () => "", save: vi.fn(), notice: vi.fn() };
    await host.actions[0].run(context);
    expect(onNotice).toHaveBeenCalledWith("exportar: sin espacio");

    mockInvoke({ note_export_prompt: () => ({ mdPath: "/tmp/prompt.md", markdown: "MD", dir: "/tmp" }) });
    await host.actions[1].run(context);
    expect(onNotice).toHaveBeenCalledWith("No hay ninguna terminal con un agente");
  });

  it("passes capy's translator, notices, confirm and clipboard features", async () => {
    const onNotice = vi.fn();
    const onConfirm = vi.fn((request) => request.run());
    const host = createCapyHost({ token: TOKEN, path: "/notes/a.capynote", onNotice, onConfirm });
    setLang("en");
    expect(host.system.t("Adjuntos")).toBe("Attachments");
    expect(host.t("Adjuntos")).toBe("Attachments");
    host.system.notice("hola");
    expect(onNotice).toHaveBeenCalledWith("hola");
    expect(host.features.history).toBe(true);
    expect(host.features.clipboardImage).toBe(false);
    expect(host.features.nativeConfirm).toBe(true);
    await expect(host.system.confirm({ message: "¿Seguir?", action: "Seguir" })).resolves.toBe(true);
    expect(onConfirm.mock.calls[0][0]).toMatchObject({ message: "¿Seguir?", action: "Seguir" });

    mocks.isTauriRuntime.mockReturnValue(true);
    const desktop = createCapyHost({ token: TOKEN });
    expect(desktop.features.clipboardImage).toBe(true);
    expect(desktop.features.nativeConfirm).toBe(false);
    await expect(desktop.system.clipboard.readImage()).resolves.toBeNull();
  });

  it("maps capy theme tokens to the editor's --cn-* variables", () => {
    const css = readFileSync(join(import.meta.dirname, "../theme.css"), "utf8");
    const start = css.indexOf(".capy-note {");
    expect(start).toBeGreaterThan(-1);
    const block = css.slice(start, css.indexOf("}", start));
    for (const [cn, capy] of [
      ["--cn-font-ui", "--font-ui"],
      ["--cn-font-mono", "--font-mono"],
      ["--cn-bg-app", "--bg-app"],
      ["--cn-bg-card", "--bg-card"],
      ["--cn-bg-raised", "--bg-raised"],
      ["--cn-fg", "--fg"],
      ["--cn-fg-muted", "--fg-muted"],
      ["--cn-accent", "--accent"],
      ["--cn-danger", "--danger"],
      ["--cn-radius-card", "--radius-card"],
      ["--cn-ease", "--ease"],
      ["--cn-shadow-pop", "--shadow-pop"],
    ]) {
      expect(block).toContain(`${cn}: var(${capy})`);
    }
  });
});
