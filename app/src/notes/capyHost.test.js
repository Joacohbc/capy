// @vitest-environment happy-dom
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  isTauriRuntime: vi.fn(() => false),
  isWebMode: vi.fn(() => false),
  openDialog: vi.fn(),
  saveDialog: vi.fn(),
  readText: vi.fn(),
  writeText: vi.fn(),
  readImage: vi.fn(),
  writeImage: vi.fn(),
}));

vi.mock("@/lib/ipc.js", () => ({
  invoke: mocks.invoke,
  isTauriRuntime: mocks.isTauriRuntime,
  isWebMode: mocks.isWebMode,
}));
vi.mock("@/lib/window.js", () => ({
  openDialog: mocks.openDialog,
  saveDialog: mocks.saveDialog,
}));
vi.mock("@/lib/clipboard.js", () => ({
  readText: mocks.readText,
  writeText: mocks.writeText,
  readImage: mocks.readImage,
  writeImage: mocks.writeImage,
  canWriteImage: () => mocks.isTauriRuntime(),
}));

import { assetBytes, hydrateDocJson, initCore, open as coreOpen, pack } from "carpinote-editor";
import { createCapyHost, draftTokenFor, draftTokenForNotePanel, draftTokenToClear } from "@/notes/capyHost.js";
import { setLang, t } from "@/lib/i18n.js";

const wasmBytes = readFileSync(join(import.meta.dirname, "../../../../capynote/packages/core-wasm/pkg/carpinote_core_wasm_bg.wasm"));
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
  mocks.openDialog.mockResolvedValue(null);
  mocks.saveDialog.mockResolvedValue(null);
});

afterEach(() => {
  setLang("es");
});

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

function arrayBufferOf(bytes) {
  return bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength);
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

function openedContents(overrides = {}) {
  return {
    stageDir: STAGE_DIR,
    contents: {
      title: "Nota",
      docJson: JSON.stringify({ version: 3, title: "Nota", blocks: [] }),
      markdown: "# Nota\n",
      meta: JSON.stringify({ version: 3, title: "Nota", custom: 1 }),
      assets: [],
      sourceVersion: 3,
      hasHistory: false,
      ...overrides,
    },
    draft: null,
    sourceVersion: 3,
    history: true,
    historyError: null,
  };
}

describe("capyHost open", () => {
  it("inspects, opens through note_open and reads the validated staged archive bytes", async () => {
    const archive = makeArchive({ title: "Nota", meta: JSON.stringify({ version: 3, title: "Nota", custom: 1 }) });
    mockInvoke({
      note_inspect: () => ({ entries: 4, compressedBytes: 1, uncompressedBytes: 1, largest: { name: "", bytes: 0 }, ratio: 0, warnings: [] }),
      note_open: () => openedContents(),
      note_archive_bytes: () => arrayBufferOf(archive),
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/nota.capynote" });
    const file = await host.bytes.openFile();
    expect(file.path).toBe("/notes/nota.capynote");
    expect(file.bytes).toBeInstanceOf(Uint8Array);
    expect(coreOpen(file.bytes).title).toBe("Nota");
    expect(callsOf("note_inspect")[0].args).toEqual({ token: TOKEN, path: "/notes/nota.capynote", host: null });
    expect(callsOf("note_open")[0].args).toEqual({ token: TOKEN, path: "/notes/nota.capynote", host: null });
    expect(callsOf("note_archive_bytes")[0].args).toEqual({ token: TOKEN });
    expect(callsOf("file_bytes")).toHaveLength(0);
  });

  it("returns null for a new untitled note", async () => {
    mockInvoke({
      note_open: () => ({ stageDir: STAGE_DIR, contents: null, draft: null, sourceVersion: 3, history: true, historyError: null }),
    });
    const host = createCapyHost({ token: TOKEN, path: "" });
    await expect(host.bytes.openFile()).resolves.toBeNull();
    expect(callsOf("note_open")[0].args.path).toBe("");
    expect(callsOf("note_inspect")).toHaveLength(0);
  });

  it("restores a draft archive with its saved doc and staged assets and marks the panel dirty", async () => {
    const stagedBytes = new Uint8Array([9, 8, 7, 6]);
    const savedDoc = JSON.stringify({ version: 3, title: "Original", blocks: [{ id: "b0", type: "paragraph", children: [] }] });
    const draftDoc = JSON.stringify({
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
      version: 1,
      path: "/notes/borrador.capynote",
      title: "Borrador",
      docJson: draftDoc,
      meta: JSON.stringify({ version: 3, title: "Borrador", custom: 1 }),
      sourceVersion: 3,
      capy: {
        saved: { docJson: savedDoc, markdown: "# Original\n" },
        assets: [{ name: "01-foto.png", stagedName: "staged-foto.png" }],
      },
    });
    mockInvoke({
      note_inspect: () => ({ warnings: [] }),
      note_open: () => ({ stageDir: STAGE_DIR, contents: null, draft, sourceVersion: 3, history: true, historyError: null }),
      note_asset_bytes: ({ name }) => {
        expect(name).toBe("staged-foto.png");
        return arrayBufferOf(stagedBytes);
      },
    });
    const onDirty = vi.fn();
    const host = createCapyHost({ token: TOKEN, path: "/notes/borrador.capynote", onDirty });
    const file = await host.bytes.openFile();
    expect(onDirty).toHaveBeenCalledWith(true);
    const opened = coreOpen(file.bytes);
    expect(JSON.parse(opened.docJson).title).toBe("Original");
    expect(opened.assets).toHaveLength(1);
    expect(assetBytes(file.bytes, opened.assets[0].index)).toEqual(stagedBytes);
    expect(JSON.parse(opened.meta).custom).toBe(1);
    const assetCall = callsOf("note_asset_bytes")[0].args;
    expect(assetCall).toEqual({ token: TOKEN, name: "staged-foto.png" });
  });

  it("migrates an old draft keeping associated files and durable assets", async () => {
    const oldDoc = {
      title: "Viejo",
      blocks: [{
        id: "b1",
        type: "paragraph",
        children: [{
          type: "chip",
          id: "c1",
          text: "\uFFFC",
          image: {
            assetName: "diagrama.svg",
            stagedName: "staged-main.png",
            caption: "Diagrama",
            width: 10,
            height: 10,
            sizeBytes: 4,
            files: [{ assetName: "diagrama.excalidraw", stagedName: "staged-assoc.excalidraw" }],
          },
        }],
      }],
    };
    const draft = JSON.stringify({ path: "", doc: oldDoc, meta: { version: 3, title: "Viejo" }, title: "Viejo", savedJson: "{}" });
    let savedDraft = null;
    const savedAssets = [];
    mockInvoke({
      note_open: () => ({ stageDir: STAGE_DIR, contents: null, draft, sourceVersion: 3, history: true, historyError: null }),
      note_asset_bytes: () => new Uint8Array([1, 2]).buffer,
      note_draft_asset_save: (bytes, options) => {
        savedAssets.push({ token: options.headers.token, name: options.headers.name, bytes: Array.from(bytes) });
      },
      note_draft: ({ token, draft: next }) => { savedDraft = { token, draft: next }; return undefined; },
      note_clear_staging_draft: () => undefined,
    });
    const host = createCapyHost({ token: TOKEN, path: "" });
    const file = await host.bytes.openFile();
    expect(file.path).toBeNull();
    const opened = coreOpen(file.bytes);
    expect(opened.assets.map((asset) => asset.name).sort()).toEqual(["01-diagrama.excalidraw", "01-diagrama.svg"]);
    expect(callsOf("note_asset_bytes").map((call) => call.args.name).sort()).toEqual(["staged-assoc.excalidraw", "staged-main.png"]);
    expect(savedDraft).toBeTruthy();
    expect(savedDraft.token).toBe("draft-u-1-p1");
    expect(savedAssets.map((asset) => asset.name).sort()).toEqual(["staged-assoc.excalidraw", "staged-main.png"]);
    expect(savedAssets.every((asset) => asset.token === savedDraft.token)).toBe(true);
    expect(savedAssets.find((asset) => asset.name === "staged-main.png").bytes).toEqual([1, 2]);
    const migrated = JSON.parse(savedDraft.draft);
    expect(migrated.version).toBe(2);
    expect(migrated.docJson).toContain("01-diagrama.excalidraw");
    expect(migrated.assets).toEqual(expect.arrayContaining([
      { exportName: "01-diagrama.svg", kind: "host", assetName: "01-diagrama.svg", key: "staged-main.png", sizeBytes: 2 },
      { exportName: "01-diagrama.excalidraw", kind: "host", assetName: "01-diagrama.excalidraw", key: "staged-assoc.excalidraw", sizeBytes: 2 },
    ]));
    expect(callsOf("note_clear_staging_draft")[0].args).toEqual({ token: TOKEN });
  });

  it("migrates a round-1 draft to v2 and reloads it without re-migrating stale staging data", async () => {
    const stagedBytes = new Uint8Array([9, 8, 7, 6]);
    const savedDoc = JSON.stringify({ version: 3, title: "Original", blocks: [{ id: "b0", type: "paragraph", children: [] }] });
    const draftDoc = JSON.stringify({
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
      version: 1,
      path: "/notes/borrador.capynote",
      title: "Borrador",
      docJson: draftDoc,
      meta: JSON.stringify({ version: 3, title: "Borrador", custom: 1 }),
      sourceVersion: 3,
      capy: {
        saved: { docJson: savedDoc, markdown: "# Original\n" },
        assets: [{ name: "01-foto.png", stagedName: "staged-foto.png" }],
      },
    });
    const draftToken = draftTokenFor("/notes/borrador.capynote");
    let stagingDraft = draft;
    let durableDraft = null;
    const durableAssets = new Map();
    const archive = makeArchive({ title: "Original" });
    mockInvoke({
      note_inspect: () => ({ warnings: [] }),
      note_open: () => ({
        stageDir: STAGE_DIR,
        contents: stagingDraft ? null : openedContents({ title: "Original", docJson: savedDoc, markdown: "# Original\n" }).contents,
        draft: stagingDraft,
        sourceVersion: 3,
        history: true,
        historyError: null,
      }),
      note_asset_bytes: ({ name }) => {
        expect(name).toBe("staged-foto.png");
        return arrayBufferOf(stagedBytes);
      },
      note_draft_asset_save: (bytes, options) => {
        durableAssets.set(options.headers.name, Array.from(bytes));
      },
      note_draft: ({ token, draft: next }) => {
        expect(token).toBe(draftToken);
        durableDraft = next;
        return undefined;
      },
      note_clear_staging_draft: ({ token }) => {
        expect(token).toBe(TOKEN);
        stagingDraft = null;
        return undefined;
      },
      note_archive_bytes: () => arrayBufferOf(archive),
      note_draft_read: () => durableDraft,
      note_draft_asset_read: ({ token, name }) => {
        expect(token).toBe(draftToken);
        return arrayBufferOf(Uint8Array.from(durableAssets.get(name)));
      },
      note_stage_bytes: (_body, options) => ({ stagedName: `restaged-${options.headers.name}`, sizeBytes: _body.byteLength }),
    });
    const onDirty = vi.fn();
    const host = createCapyHost({ token: TOKEN, path: "/notes/borrador.capynote", onDirty });
    const file = await host.bytes.openFile();
    expect(onDirty).toHaveBeenCalledWith(true);
    expect(JSON.parse(durableDraft)).toEqual({
      version: 2,
      title: "Borrador",
      docJson: draftDoc,
      meta: JSON.stringify({ version: 3, title: "Borrador", custom: 1 }),
      sourceVersion: 3,
      fileVersion: "unknown",
      assets: [{ exportName: "01-foto.png", kind: "host", assetName: "01-foto.png", key: "staged-foto.png", sizeBytes: 4 }],
    });
    expect(durableAssets.get("staged-foto.png")).toEqual(Array.from(stagedBytes));
    expect(callsOf("note_clear_staging_draft")[0].args).toEqual({ token: TOKEN });
    const opened = coreOpen(file.bytes);
    expect(JSON.parse(opened.docJson).title).toBe("Original");
    expect(callsOf("note_draft")).toHaveLength(1);

    // Reload: note_open no longer returns staging data; drafts.read and restoreAsset use v2.
    const reloaded = createCapyHost({ token: TOKEN, path: "/notes/borrador.capynote" });
    const reopened = await reloaded.bytes.openFile();
    expect(reopened.path).toBe("/notes/borrador.capynote");
    await expect(reloaded.drafts.read()).resolves.toBe(durableDraft);
    await expect(reloaded.drafts.restoreAsset({ key: "staged-foto.png", name: "foto.png" })).resolves.toEqual({
      stagedName: "restaged-foto.png",
      sizeBytes: 4,
    });
    expect(callsOf("note_draft_asset_read").at(-1).args).toEqual({ token: draftToken, name: "staged-foto.png" });
    expect(callsOf("note_open")).toHaveLength(2);
    expect(callsOf("note_draft_asset_save")).toHaveLength(1);
    expect(callsOf("note_draft")).toHaveLength(1);
    expect(callsOf("note_clear_staging_draft")).toHaveLength(1);
    expect(callsOf("note_asset_bytes")).toHaveLength(1);
  });

  it("passes the SSH host to every note command for a remote panel", async () => {
    const archive = makeArchive({ title: "Remota" });
    const onNotice = vi.fn();
    const onConfirm = vi.fn((request) => request.run());
    mockInvoke({
      note_inspect: () => ({ warnings: [] }),
      note_open: () => openedContents({ title: "Remota", docJson: JSON.stringify({ version: 3, title: "Remota", blocks: [] }) }),
      note_archive_bytes: () => arrayBufferOf(archive),
      note_stage_bytes: () => ({ stagedName: "staged-1", sizeBytes: 1 }),
      note_save: () => rustStatus(),
      note_discard_staged: () => undefined,
      note_draft: () => undefined,
      note_export_prompt: () => ({ mdPath: "/tmp/prompt.md", markdown: "MD", dir: "/tmp" }),
    });
    const host = createCapyHost({ token: TOKEN, path: "/home/pi/n.capynote", remoteHost: "pi", onNotice, onConfirm });
    await host.bytes.openFile();
    await host.bytes.saveFile({ path: "/home/pi/n.capynote", bytes: makeArchive({ title: "Remota", assets: [{ exportName: "01-a.png", bytes: new Uint8Array([1]) }] }) });
    await host.actions[0].run({ host, getDoc: () => hydratedDoc, getMarkdown: () => "", save: vi.fn(), notice: vi.fn() });
    expect(callsOf("note_inspect")[0].args.host).toBe("pi");
    expect(callsOf("note_open")[0].args.host).toBe("pi");
    expect(callsOf("note_save")[0].args.host).toBe("pi");
    expect(callsOf("note_export_prompt")[0].args.host).toBe("pi");
  });

  it("confirms inspect warnings before note_open extracts and cancels without extracting", async () => {
    const onConfirm = vi.fn((request) => request.cancel());
    mockInvoke({
      note_inspect: () => ({ entries: 2, compressedBytes: 1, uncompressedBytes: 1, largest: { name: "a.png", bytes: 1 }, ratio: 1, warnings: ["La nota comprimida supera el umbral de 250 MB."] }),
      note_open: () => openedContents(),
      note_archive_bytes: () => new ArrayBuffer(0),
      note_discard_cached: () => undefined,
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/grande.capynote", onConfirm });
    await expect(host.bytes.openFile()).rejects.toThrow("Se canceló la apertura de la nota.");
    expect(callsOf("note_open")).toHaveLength(0);
    expect(callsOf("note_discard_cached")[0].args).toEqual({ token: TOKEN });

    let inspected = null;
    const archive = makeArchive({ title: "Grande" });
    const onAccept = vi.fn((request) => { inspected = request; request.run(); });
    mockInvoke({
      note_inspect: () => ({ entries: 2, compressedBytes: 1, uncompressedBytes: 1, largest: { name: "a.png", bytes: 1 }, ratio: 1, warnings: ["La nota comprimida supera el umbral de 250 MB."] }),
      note_open: () => openedContents({ title: "Grande" }),
      note_archive_bytes: () => arrayBufferOf(archive),
    });
    const accepted = createCapyHost({ token: TOKEN, path: "/notes/grande.capynote", onConfirm: onAccept });
    await accepted.bytes.openFile();
    expect(callsOf("note_open")).toHaveLength(1);
    expect(onAccept).toHaveBeenCalledTimes(1);
    // The editor's own core.inspect confirm for the same warnings must not ask twice.
    await expect(accepted.system.confirm({ kind: "inspect", message: inspected.message, detail: inspected.detail, action: inspected.action })).resolves.toBe(true);
    expect(onAccept).toHaveBeenCalledTimes(1);
  });
});

describe("capyHost save", () => {
  it("saves a packed archive through note_save with its version and staged assets, and refreshes history", async () => {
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
      note_save: () => rustStatus({ total: 2 }),
      note_discard_staged: () => undefined,
      note_draft: () => undefined,
    });
    const onDirty = vi.fn();
    const onSaveSettled = vi.fn();
    const host = createCapyHost({ token: TOKEN, path: "/notes/guardar.capynote", onDirty, onSaveSettled });
    const saved = await host.bytes.saveFile({ path: "/notes/guardar.capynote", bytes: archive });
    expect(saved).toEqual({
      path: "/notes/guardar.capynote",
      version: null,
      history: {
        current: "h1",
        undo: null,
        redo: null,
        total: 2,
        commits: [{ id: "h1", message: "Editar", time: 1700000000000, trailers: [] }],
      },
    });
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
    expect(callsOf("note_draft")).toHaveLength(0);
  });

  it("saves a v4 note with associated files through note_stage_bytes without media-format rejection", async () => {
    const archive = makeArchive({
      title: "Asociados",
      version: 4,
      meta: JSON.stringify({ version: 4, title: "Asociados" }),
      assets: [
        { exportName: "01-diagrama.svg", bytes: new Uint8Array([1]) },
        { exportName: "01-diagrama.excalidraw", bytes: new Uint8Array([2, 3]) },
      ],
    });
    mockInvoke({
      note_stage_bytes: (_body, options) => ({ stagedName: `staged-${options.headers.name}`, sizeBytes: _body.byteLength }),
      note_save: () => rustStatus(),
      note_discard_staged: () => undefined,
      note_draft: () => undefined,
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/asociados.capynote" });
    await host.bytes.saveFile({ path: "/notes/asociados.capynote", bytes: archive });
    expect(callsOf("note_stage_bytes").map((call) => call.options.headers.name)).toEqual(["01-diagrama.svg", "01-diagrama.excalidraw"]);
    expect(callsOf("note_save")[0].args.payload.assets).toEqual([
      { stagedName: "staged-01-diagrama.svg", exportName: "01-diagrama.svg" },
      { stagedName: "staged-01-diagrama.excalidraw", exportName: "01-diagrama.excalidraw" },
    ]);
  });

  it("asks where to save an untitled note, updates the panel path and moves the draft token", async () => {
    const archive = makeArchive({ title: "Nueva" });
    mocks.saveDialog.mockResolvedValue("/ws/nueva");
    mockInvoke({
      note_save: () => rustStatus(),
      note_draft: () => undefined,
    });
    const onPath = vi.fn();
    const onDirty = vi.fn();
    const onSaveSettled = vi.fn();
    const host = createCapyHost({ token: TOKEN, path: "", defaultDir: "/ws", onPath, onDirty, onSaveSettled });
    await host.drafts.write(JSON.stringify({ version: 2, title: "Nueva", docJson: "{}", meta: "{}", sourceVersion: 3 }));
    const untitledToken = callsOf("note_draft")[0].args.token;
    expect(untitledToken).toMatch(/^draft-u-/);
    const saved = await host.bytes.saveFile({ path: "nueva.carpi", bytes: archive });
    expect(mocks.saveDialog).toHaveBeenCalledWith({
      title: t("Guardar nota"),
      defaultPath: "/ws/nueva.carpi",
      filters: [{ name: t("Nota de capy"), extensions: ["carpi", "capynote"] }],
    });
    expect(callsOf("note_save")[0].args.path).toBe("/ws/nueva.carpi");
    expect(saved.path).toBe("/ws/nueva.carpi");
    expect(onPath).toHaveBeenCalledWith("/ws/nueva.carpi");
    expect(onDirty).toHaveBeenCalledWith(false);
    expect(onSaveSettled).toHaveBeenCalledWith(true);
    expect(callsOf("note_draft").at(-1).args).toEqual({ token: untitledToken, draft: null });
    await host.drafts.write(JSON.stringify({ version: 2, title: "Nueva", docJson: "{}", meta: "{}", sourceVersion: 3 }));
    expect(callsOf("note_draft").at(-1).args.token).toBe(draftTokenFor("/ws/nueva.carpi"));
  });

  it("returns cancelled from saveFile when the dialog is cancelled", async () => {
    const archive = makeArchive({ title: "Nueva" });
    mocks.saveDialog.mockResolvedValue(null);
    mockInvoke({ note_save: () => rustStatus() });
    const onSaveSettled = vi.fn();
    const onDirty = vi.fn();
    const host = createCapyHost({ token: TOKEN, path: "", onSaveSettled, onDirty });
    await expect(host.bytes.saveFile({ path: "nueva.capynote", bytes: archive })).resolves.toEqual({ cancelled: true });
    expect(callsOf("note_save")).toHaveLength(0);
    expect(onSaveSettled).toHaveBeenCalledWith(false);
    expect(onDirty).not.toHaveBeenCalledWith(false);
  });

  it("asks before replacing a note that changed on disk, and keeps both when the user cancels", async () => {
    const archive = makeArchive({ title: "Api" });
    const path = "/h/.local/state/capy/space-memory/s1/memory/api.carpi";
    const answers = [{ conflict: true, kept: true, version: "v2" }, { conflict: true, version: "v3" }, rustStatus({ version: "v4", conflict: false }), rustStatus({ version: "v5", conflict: false })];
    mockInvoke({ note_open: () => ({ ...openedContents(), version: "v1" }), note_archive_bytes: () => archive, note_save: () => answers.shift(), note_inspect: () => null });
    let accept = false;
    const onConfirm = vi.fn((request) => (accept ? request.run() : request.cancel()));
    const onDirty = vi.fn();
    const host = createCapyHost({ token: TOKEN, path, onConfirm, onDirty });
    expect((await host.bytes.openFile()).version).toBe("v1");
    expect(await host.bytes.saveFile({ path, bytes: archive })).toEqual({ cancelled: true });
    expect(onConfirm.mock.calls[0][0].detail).toContain("historial de la memoria");
    expect(onDirty).not.toHaveBeenCalledWith(false);
    accept = true;
    expect((await host.bytes.saveFile({ path, bytes: archive })).version).toBe("v4");
    await host.bytes.saveFile({ path, bytes: archive });
    expect(onConfirm.mock.calls.at(-1)[0].detail).toContain("se pierde");
    expect(callsOf("note_save").map((call) => call.args.expected)).toEqual(["v1", "v1", "v3", "v4"]);
  });

  it("asks before a recovered draft replaces what was saved after it, unless it is discarded", async () => {
    const archive = makeArchive({ title: "Api" });
    const path = "/notes/api.carpi";
    mockInvoke({ note_open: () => ({ ...openedContents(), version: "v2" }), note_archive_bytes: () => archive, note_save: () => rustStatus({ version: "v3", conflict: false }), note_inspect: () => null, note_draft: () => null, note_draft_read: () => JSON.stringify({ version: 2, docJson: "{}", fileVersion: "v1" }) });
    for (const [isKept, expected] of [[true, "v1"], [false, "v2"]]) {
      const host = createCapyHost({ token: TOKEN, path });
      expect((await host.bytes.openFile()).version).toBe("v2");
      await host.drafts.read();
      if (!isKept) await host.drafts.write(null);
      await host.bytes.saveFile({ path, bytes: archive });
      expect(callsOf("note_save").at(-1).args.expected).toBe(expected);
    }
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

  it("does not re-create a stale draft for the old token when saving as another path", async () => {
    const archive = makeArchive({ title: "Limpia" });
    const writes = [];
    let releaseFirst = null;
    mocks.saveDialog.mockResolvedValue("/notes/limpia.capynote");
    mockInvoke({
      note_stage_bytes: () => ({ stagedName: "staged-1", sizeBytes: 1 }),
      note_save: () => rustStatus(),
      note_discard_staged: () => undefined,
      note_draft: async ({ token, draft }) => {
        writes.push({ token, draft });
        if (writes.length === 1 && draft) {
          await new Promise((resolve) => { releaseFirst = resolve; });
        }
      },
    });
    const host = createCapyHost({ token: TOKEN, path: "" });
    const draftPromise = host.drafts.write(JSON.stringify({
      version: 2,
      title: "Limpia",
      docJson: JSON.stringify({ version: 3, title: "Limpia", blocks: [{ id: "b1", type: "paragraph", children: [] }] }),
      meta: "{}",
      sourceVersion: 3,
    }));
    const savePromise = host.bytes.saveFile({ path: "limpia.capynote", bytes: archive });
    while (!releaseFirst) await new Promise((resolve) => setTimeout(resolve, 0));
    releaseFirst();
    await Promise.all([draftPromise, savePromise]);
    const untitledToken = writes[0].token;
    expect(writes.at(-1)).toEqual({ token: untitledToken, draft: null });
    await host.drafts.write(JSON.stringify({ version: 2, title: "Nueva", docJson: "{}", meta: "{}", sourceVersion: 3 }));
    expect(writes.at(-1).token).toBe(draftTokenFor("/notes/limpia.capynote"));
  });
});

describe("capyHost staging and drafts", () => {
  it("stages bytes and blobs through note_stage_bytes and reads them back with note_asset_bytes", async () => {
    const archive = makeArchive({ title: "Staging" });
    mockInvoke({
      note_inspect: () => ({ warnings: [] }),
      note_open: () => openedContents({ title: "Staging", docJson: "{}", markdown: "", meta: "{}" }),
      note_archive_bytes: () => arrayBufferOf(archive),
      note_asset_bytes: ({ name }) => {
        expect(name).toBe("staged-1.png");
        return new Uint8Array([5, 6]).buffer;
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
    expect(callsOf("note_asset_bytes").at(-1).args).toEqual({ token: TOKEN, name: "staged-1.png" });
  });

  it("translates the missing stagedName backend error", async () => {
    setLang("en");
    mockInvoke({ note_stage_bytes: () => ({}) });
    const host = createCapyHost({ token: TOKEN });
    await expect(host.bytes.stageAsset({ name: "a.png", bytes: new Uint8Array([1]) })).rejects.toThrow("the backend did not return stagedName");
  });

  it("picks files with the native dialog through note_media_bytes", async () => {
    mocks.openDialog.mockResolvedValue(["/tmp/uno.png", "/tmp/dos.mp4"]);
    mockInvoke({
      note_media_bytes: ({ path }) => (path.endsWith("uno.png") ? new Uint8Array([1]).buffer : new Uint8Array([2, 3]).buffer),
    });
    const host = createCapyHost({ token: TOKEN });
    const options = { multiple: true, title: "Insertar", filters: [{ name: "Imágenes", extensions: ["png"] }] };
    const files = await host.bytes.pickFile(options);
    expect(mocks.openDialog).toHaveBeenCalledWith({ multiple: true, title: "Insertar", filters: options.filters });
    expect(files).toEqual([
      { name: "uno.png", bytes: new Uint8Array([1]) },
      { name: "dos.mp4", bytes: new Uint8Array([2, 3]) },
    ]);
    expect(callsOf("file_bytes")).toHaveLength(0);
    mocks.openDialog.mockResolvedValue(null);
    expect(await host.bytes.pickFile(options)).toEqual([]);
  });

  it("writes raw version 2 drafts keyed per document path and reads them with the same token", async () => {
    const archive = makeArchive({ title: "Draft" });
    mockInvoke({
      note_inspect: () => ({ warnings: [] }),
      note_open: () => openedContents({
        title: "Draft",
        docJson: JSON.stringify({ version: 3, title: "Draft", blocks: [] }),
        markdown: "Guardado\n",
        assets: [{ archivePath: "assets/01-foto.png", assetName: "01-foto.png", stagedName: "load-2-01-foto.png", sizeBytes: 4 }],
      }),
      note_archive_bytes: () => arrayBufferOf(archive),
      note_draft: () => undefined,
      note_draft_read: () => JSON.stringify({ version: 2, docJson: "{}" }),
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/draft.capynote" });
    await host.bytes.openFile();
    const snapshot = JSON.stringify({
      version: 2,
      title: "Draft",
      docJson: JSON.stringify({
        version: 3,
        title: "Draft",
        blocks: [{ id: "b1", type: "paragraph", children: [{ type: "chip", id: "c1", archivePath: "assets/01-foto.png", assetName: "foto.png" }] }],
      }),
      meta: "{}",
      sourceVersion: 3,
      fileVersion: "unknown",
      assets: [{ exportName: "01-foto.png", kind: "archive", assetName: "01-foto.png", archivePath: "assets/01-foto.png", index: 2, sizeBytes: 4 }],
    });
    await host.drafts.write(snapshot);
    const call = callsOf("note_draft")[0].args;
    const token = draftTokenFor("/notes/draft.capynote");
    expect(token).toMatch(/^draft-[0-9a-f]{16}$/);
    expect(token).not.toContain(TOKEN);
    expect(call).toEqual({ token, draft: snapshot });
    await expect(host.drafts.read()).resolves.toBe('{"version":2,"docJson":"{}"}');
    expect(callsOf("note_draft_read")[0].args).toEqual({ token });

    const other = createCapyHost({ token: TOKEN, path: "/notes/otra.capynote" });
    mockInvoke({ note_draft: () => undefined });
    await other.drafts.write("{}");
    expect(callsOf("note_draft").at(-1).args.token).not.toBe(token);
  });

  it("persists referenced host draft assets before the snapshot and restores them by key", async () => {
    mockInvoke({
      note_asset_bytes: () => arrayBufferOf(new Uint8Array([4, 5])),
      note_stage_bytes: (_body, options) => ({ stagedName: `restored-${options.headers.name}`, sizeBytes: _body.byteLength }),
      note_draft_asset_save: () => undefined,
      note_draft_asset_read: () => arrayBufferOf(new Uint8Array([4, 5])),
      note_draft: () => undefined,
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/assets.capynote" });
    await host.drafts.write("{\"version\":2}", [
      { key: "00000001-foto.png", name: "foto.png", stagedName: "00000001-foto.png" },
      { key: "jump-1-foto.png", name: "pegada.png", bytes: new Uint8Array([9]) },
    ]);
    const assetSaves = callsOf("note_draft_asset_save");
    expect(assetSaves).toHaveLength(2);
    expect(Array.from(assetSaves[0].args)).toEqual([4, 5]);
    expect(assetSaves[0].options).toEqual({ headers: { token: draftTokenFor("/notes/assets.capynote"), name: "00000001-foto.png" } });
    expect(Array.from(assetSaves[1].args)).toEqual([9]);
    expect(assetSaves[1].options.headers.name).toBe("jump-1-foto.png");
    const saveIndex = mocks.invoke.mock.calls.findIndex(([cmd]) => cmd === "note_draft_asset_save");
    const snapshotIndex = mocks.invoke.mock.calls.findIndex(([cmd]) => cmd === "note_draft");
    expect(saveIndex).toBeLessThan(snapshotIndex);

    const restored = await host.drafts.restoreAsset({ key: "00000001-foto.png", name: "foto.png" });
    expect(restored).toEqual({ stagedName: "restored-foto.png", sizeBytes: 2 });
    expect(callsOf("note_draft_asset_read")[0].args).toEqual({ token: draftTokenFor("/notes/assets.capynote"), name: "00000001-foto.png" });
    expect(callsOf("note_stage_bytes")[0].options).toEqual({ headers: { token: TOKEN, name: "foto.png" } });
  });

  it("clears the old path draft and switches tokens when Save As changes the document path", async () => {
    const archive = makeArchive({ title: "Otra" });
    mocks.saveDialog.mockResolvedValue("/notes/otra.capynote");
    mockInvoke({
      note_stage_bytes: () => ({ stagedName: "staged-1", sizeBytes: 1 }),
      note_save: () => rustStatus(),
      note_discard_staged: () => undefined,
      note_draft: () => undefined,
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/una.capynote", defaultDir: "/notes" });
    await host.bytes.saveFile({ suggestedName: "otra.capynote", bytes: archive });
    expect(mocks.saveDialog).toHaveBeenCalledWith({
      title: t("Guardar nota"),
      defaultPath: "/notes/otra.capynote",
      filters: [{ name: t("Nota de capy"), extensions: ["carpi", "capynote"] }],
    });
    expect(callsOf("note_draft")[0].args).toEqual({ token: draftTokenFor("/notes/una.capynote"), draft: null });
    await host.drafts.write("{}");
    expect(callsOf("note_draft").at(-1).args.token).toBe(draftTokenFor("/notes/otra.capynote"));
  });

  it("sanitizes restored draft asset names to plain staging names", async () => {
    const staged = [];
    mockInvoke({
      note_draft_asset_read: () => arrayBufferOf(new Uint8Array([1])),
      note_stage_bytes: (_body, options) => {
        staged.push(options.headers.name);
        return { stagedName: `s-${options.headers.name}`, sizeBytes: 1 };
      },
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/rara.capynote" });
    await expect(host.drafts.restoreAsset({ key: "k1", name: "a:b.png" })).resolves.toEqual({ stagedName: "s-a_b.png", sizeBytes: 1 });
    await expect(host.drafts.restoreAsset({ key: "k2", name: "aux.png" })).resolves.toEqual({ stagedName: "s-asset-aux.png", sizeBytes: 1 });
    await expect(host.drafts.restoreAsset({ key: "k3", name: ".hidden.png" })).resolves.toEqual({ stagedName: "s-hidden.png", sizeBytes: 1 });
    expect(staged).toEqual(["a_b.png", "asset-aux.png", "hidden.png"]);
  });

  it("scopes draft tokens by remote host so local and SSH notes with the same path differ", async () => {
    const local = draftTokenFor("/srv/nota.capynote");
    expect(local).toBe(draftTokenFor("/srv/nota.capynote", null));
    expect(local).toBe(draftTokenFor("/srv/nota.capynote", ""));
    const pi = draftTokenFor("/srv/nota.capynote", "pi");
    expect(pi).not.toBe(local);
    expect(draftTokenFor("/srv/nota.capynote", "otro")).not.toBe(pi);
    mockInvoke({ note_draft: () => undefined });
    const remote = createCapyHost({ token: TOKEN, path: "/srv/nota.capynote", remoteHost: "pi" });
    await remote.drafts.write("{}");
    expect(callsOf("note_draft")[0].args).toEqual({ token: pi, draft: "{}" });
  });

  it("keeps the SSH host in the draft token after Save As", async () => {
    const archive = makeArchive({ title: "Otra" });
    mocks.saveDialog.mockResolvedValue("/srv/otra.capynote");
    mockInvoke({
      note_stage_bytes: () => ({ stagedName: "staged-1", sizeBytes: 1 }),
      note_save: () => rustStatus(),
      note_discard_staged: () => undefined,
      note_draft: () => undefined,
    });
    const host = createCapyHost({ token: TOKEN, path: "/srv/una.capynote", remoteHost: "pi", defaultDir: "/srv" });
    await host.bytes.saveFile({ suggestedName: "otra.capynote", bytes: archive });
    expect(callsOf("note_draft")[0].args).toEqual({ token: draftTokenFor("/srv/una.capynote", "pi"), draft: null });
    await host.drafts.write("{}");
    expect(callsOf("note_draft").at(-1).args.token).toBe(draftTokenFor("/srv/otra.capynote", "pi"));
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

  it("checkpoints asset descriptors without re-staging bytes and without writing drafts", async () => {
    const archive = makeArchive({ title: "Historial" });
    mockInvoke({
      note_inspect: () => ({ warnings: [] }),
      note_open: () => openedContents({
        title: "Historial",
        docJson: "{}",
        markdown: "",
        meta: JSON.stringify({ version: 3, title: "Historial", custom: 1 }),
        assets: [
          { archivePath: "assets/01-a.png", assetName: "01-a.png", stagedName: "load-2-01-a.png", sizeBytes: 2 },
          { archivePath: "assets/01-data.excalidraw", assetName: "01-data.excalidraw", stagedName: "load-3-01-data.excalidraw", sizeBytes: 2 },
        ],
      }),
      note_archive_bytes: () => arrayBufferOf(archive),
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
      trailers: [{ key: "Asset", value: "c1" }],
      assets: [
        { name: "01-a.png", stagedName: "01-a.png" },
        { name: "01-data.excalidraw", stagedName: "01-data.excalidraw" },
      ],
    });
    expect(status.total).toBe(2);
    expect(callsOf("note_stage_bytes")).toHaveLength(0);
    expect(callsOf("note_draft")).toHaveLength(0);
    const checkpointCall = callsOf("note_checkpoint")[0].args;
    expect(checkpointCall.token).toBe(TOKEN);
    expect(checkpointCall.message).toBe("Formato");
    expect(checkpointCall.payload.trailers).toEqual([{ key: "Asset", value: "c1" }]);
    expect(checkpointCall.payload).toMatchObject({
      markdown: "# Historial\n",
      title: "Historial",
      assets: [
        { stagedName: "load-2-01-a.png", exportName: "01-a.png" },
        { stagedName: "load-3-01-data.excalidraw", exportName: "01-data.excalidraw" },
      ],
    });
    expect(JSON.parse(checkpointCall.payload.meta)).toMatchObject({ version: 3, custom: 1 });
  });

  it("accepts legacy checkpoint asset bytes by staging them", async () => {
    mockInvoke({
      note_inspect: () => ({ warnings: [] }),
      note_open: () => openedContents({ docJson: "{}", markdown: "" }),
      note_archive_bytes: () => arrayBufferOf(makeArchive({})),
      note_stage_bytes: (_body, options) => ({ stagedName: `staged-${options.headers.name}`, sizeBytes: _body.byteLength }),
      note_checkpoint: () => rustStatus(),
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/legacy.capynote" });
    await host.bytes.openFile();
    await host.history.checkpoint({ markdown: "", docJson: "{}", title: "", assets: [{ name: "01-a.png", bytes: new Uint8Array([4, 4]) }] });
    expect(callsOf("note_stage_bytes")).toHaveLength(1);
    expect(callsOf("note_checkpoint")[0].args.payload.assets).toEqual([{ stagedName: "staged-01-a.png", exportName: "01-a.png" }]);
  });

  it("jumps to a checkpoint and returns its assets from staging by name", async () => {
    const archive = makeArchive({ title: "Salto" });
    mockInvoke({
      note_inspect: () => ({ warnings: [] }),
      note_open: () => openedContents({ title: "Salto", docJson: "{}", markdown: "", meta: "{}" }),
      note_archive_bytes: () => arrayBufferOf(archive),
      note_asset_bytes: ({ name }) => {
        expect(name).toBe("hist-abc-01-a.png");
        return new Uint8Array([7, 7]).buffer;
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
    expect(jumped.assets).toEqual([{ name: "01-a.png", stagedName: "hist-abc-01-a.png", bytes: new Uint8Array([7, 7]) }]);
    expect(onDirty).toHaveBeenCalledWith(true);
  });

  it("surfaces open-time history errors and retries transient failures", async () => {
    const archive = makeArchive({ title: "Rota" });
    mockInvoke({
      note_inspect: () => ({ warnings: [] }),
      note_open: () => ({ ...openedContents({ title: "Rota", docJson: "{}", markdown: "", meta: "{}" }), historyError: "historial inválido" }),
      note_archive_bytes: () => arrayBufferOf(archive),
      note_history: () => rustStatus(),
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/rota.capynote" });
    await host.bytes.openFile();
    await expect(host.history.status()).rejects.toThrow("historial inválido");
    expect(callsOf("note_history")).toHaveLength(0);
    await expect(host.history.checkpoint({ markdown: "", docJson: "", title: "", assets: [] })).rejects.toThrow("historial inválido");

    let failures = 1;
    mockInvoke({
      note_history: () => {
        if (failures > 0) { failures -= 1; return Promise.reject(new Error("bundle corrupto")); }
        return rustStatus();
      },
    });
    const second = createCapyHost({ token: TOKEN, path: "/notes/rota.capynote" });
    await expect(second.history.status()).rejects.toThrow("bundle corrupto");
    await expect(second.history.status()).resolves.toMatchObject({ total: 1 });
    expect(callsOf("note_history")).toHaveLength(2);
    let checkpoints = 0;
    mockInvoke({
      note_history: () => Promise.reject(new Error("temporal")),
      note_checkpoint: () => { checkpoints += 1; return rustStatus({ total: 3 }); },
    });
    await expect(second.history.status()).rejects.toThrow("temporal");
    await expect(second.history.checkpoint({ markdown: "", docJson: "{}", title: "", assets: [] })).resolves.toMatchObject({ total: 3 });
    expect(checkpoints).toBe(1);
    mockInvoke({ note_history: () => rustStatus({ total: 3 }) });
    await expect(second.history.status()).resolves.toMatchObject({ total: 3 });
  });
});

describe("note draft close cleanup", () => {
  const notePanel = (id, path) => ({ id, kind: "note", state: { path } });

  it("derives draft tokens for saved and untitled note panels", () => {
    expect(draftTokenForNotePanel(notePanel("n1", "/notes/a.capynote"), "pi")).toBe(draftTokenFor("/notes/a.capynote", "pi"));
    expect(draftTokenForNotePanel(notePanel("n1", "/notes/a.capynote"), null)).toBe(draftTokenFor("/notes/a.capynote"));
    expect(draftTokenForNotePanel(notePanel("n1", ""), "pi")).toBe("draft-u-1-n1");
  });

  it("clears unmounted note drafts unless another live panel shares the saved document", () => {
    const closing = notePanel("n1", "/notes/a.capynote");
    expect(draftTokenToClear(closing, null, [])).toBe(draftTokenFor("/notes/a.capynote"));
    expect(draftTokenToClear(notePanel("u1", ""), null, [notePanel("u2", "")])).toBe("draft-u-1-u1");
    expect(draftTokenToClear(closing, null, [{ panel: notePanel("n2", "/notes/a.capynote"), remoteHost: null }])).toBeNull();
    expect(draftTokenToClear(closing, "pi", [{ panel: notePanel("n2", "/notes/a.capynote"), remoteHost: null }]))
      .toBe(draftTokenFor("/notes/a.capynote", "pi"));
    expect(draftTokenToClear({ id: "e1", kind: "editor", state: { path: closing.state.path } }, null, [])).toBeNull();
  });
});

describe("capyHost actions and system", () => {
  it("offers Exportar prompt and Pegar en la terminal de un agente with archive assets", async () => {
    const archive = makeArchive({ title: "Prueba", assets: [{ exportName: "01-a.png", bytes: new Uint8Array([1]) }] });
    const docWithArchiveAsset = hydrateDocJson(RAW_DOC, new Map([
      ["assets/01-a.png", { assetName: "a.png", stagedName: "load-4-01-a.png", relPath: "load-4-01-a.png", width: 10, height: 10, sizeBytes: 1 }],
    ]));
    mockInvoke({
      note_inspect: () => ({ warnings: [] }),
      note_open: () => openedContents({
        title: "Prueba",
        docJson: JSON.stringify(RAW_DOC),
        assets: [{ archivePath: "assets/01-a.png", assetName: "01-a.png", stagedName: "load-4-01-a.png", sizeBytes: 1 }],
      }),
      note_archive_bytes: () => arrayBufferOf(archive),
      note_export_prompt: () => ({ mdPath: "/tmp/prompt.md", markdown: "Hola ![cap](/tmp/assets/01-a.png)\n", dir: "/tmp" }),
    });
    const onNotice = vi.fn();
    const onSendToAgent = vi.fn();
    const host = createCapyHost({ token: TOKEN, path: "/notes/a.capynote", onNotice, onSendToAgent });
    await host.bytes.openFile();
    expect(host.actions.map((action) => action.label)).toEqual(["Exportar prompt", "Pegar en la terminal de un agente"]);
    const context = { host, getDoc: () => docWithArchiveAsset, getMarkdown: () => "", save: vi.fn(), notice: vi.fn() };

    await host.actions[0].run(context);
    const exportCall = callsOf("note_export_prompt")[0].args;
    expect(exportCall).toEqual({
      token: TOKEN,
      slug: "prueba",
      markdown: "Hola ![cap]({{ASSETS}}/01-a.png)\n",
      assets: [{ stagedName: "load-4-01-a.png", exportName: "01-a.png" }],
      host: null,
    });
    expect(mocks.writeText).toHaveBeenCalledWith("/tmp/prompt.md");
    expect(onNotice).toHaveBeenCalledWith("Ruta copiada: /tmp/prompt.md");

    await host.actions[1].run(context);
    expect(onSendToAgent).toHaveBeenCalledWith("Hola ![cap](/tmp/assets/01-a.png)\n");

    const copied = host.system.exportSelection("Hola ![cap](assets/01-a.png)", [{ name: "01-a.png", exportName: "01-a.png", stagedName: "load-4-01-a.png" }]);
    expect(copied).toBe(`Hola ![cap](${STAGE_DIR}/assets/load-4-01-a.png)`);
  });

  it("maps accepted archive names to safe staging identities for export and selection", async () => {
    const archive = makeArchive({ title: "Rara" });
    const rawDoc = {
      version: 3,
      title: "Rara",
      blocks: [{
        id: "b1",
        type: "paragraph",
        children: [
          { type: "chip", id: "c1", archivePath: "assets/a:b.png", assetName: "a:b.png", caption: "rara", width: 10, height: 10, sizeBytes: 1 },
        ],
      }],
    };
    const doc = hydrateDocJson(rawDoc, new Map([
      ["assets/a:b.png", { assetName: "a:b.png", stagedName: "load-1-a_b.png", relPath: "load-1-a_b.png", width: 10, height: 10, sizeBytes: 1 }],
    ]));
    mockInvoke({
      note_inspect: () => ({ warnings: [] }),
      note_open: () => openedContents({
        title: "Rara",
        docJson: JSON.stringify(rawDoc),
        assets: [{ archivePath: "assets/a:b.png", assetName: "a:b.png", stagedName: "load-1-a_b.png", sizeBytes: 1 }],
      }),
      note_archive_bytes: () => arrayBufferOf(archive),
      note_export_prompt: () => ({ mdPath: "/tmp/prompt.md", markdown: "MD", dir: "/tmp" }),
    });
    const host = createCapyHost({ token: TOKEN, path: "/notes/rara.capynote" });
    await host.bytes.openFile();
    const context = { host, getDoc: () => doc, getMarkdown: () => "", save: vi.fn(), notice: vi.fn() };
    await host.actions[0].run(context);
    const exportCall = callsOf("note_export_prompt")[0].args;
    expect(exportCall.assets).toEqual([{ stagedName: "load-1-a_b.png", exportName: "01-a-b.png" }]);
    expect(exportCall.markdown).toContain("/01-a-b.png");
    const copied = host.system.exportSelection("![rara](assets/01-a-b.png)", [
      { name: "01-a-b.png", assetName: "a:b.png", stagedName: "load-1-a_b.png" },
    ]);
    expect(copied).toBe(`![rara](${STAGE_DIR}/assets/load-1-a_b.png)`);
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

  it("falls back to the editor's own translation for texts capy does not have", () => {
    setLang("en");
    const host = createCapyHost({ token: TOKEN });
    expect(t("Copiar imagen")).toBe("Copiar imagen");
    expect(host.t("Copiar imagen")).toBe("Copy image");
    expect(host.t("Adjuntos")).toBe(t("Adjuntos"));
  });

  it("saves with .carpi by default and keeps the extension of older notes", async () => {
    for (const [chosen, expected] of [["/n/a", "/n/a.carpi"], ["/n/b.carpi", "/n/b.carpi"], ["/n/c.capynote", "/n/c.capynote"]]) {
      mocks.invoke.mockReset();
      mockInvoke({
        note_open: () => openedContents(),
        note_save: () => ({ version: null }),
        note_history: () => rustStatus(),
        note_draft: () => undefined,
      });
      mocks.saveDialog.mockResolvedValue(chosen);
      const saved = await createCapyHost({ token: TOKEN }).bytes.saveFile({ suggestedName: "a.carpi", bytes: makeArchive() });
      expect(saved.path).toBe(expected);
    }
  });

  it("passes capy's translator, notices, confirm, clipboard, language and localized default filename", async () => {
    const onNotice = vi.fn();
    const onConfirm = vi.fn((request) => request.run());
    const host = createCapyHost({ token: TOKEN, path: "/notes/a.capynote", onNotice, onConfirm });
    setLang("en");
    expect(host.system.t("Adjuntos")).toBe("Attachments");
    expect(host.t("Adjuntos")).toBe("Attachments");
    expect(host.system.defaultFilename("")).toBe("untitled.carpi");
    expect(host.system.defaultFilename("Mi nota")).toBe("mi-nota.carpi");
    host.system.notice("hola");
    expect(onNotice).toHaveBeenCalledWith("hola");
    expect(host.features.history).toBe(true);
    expect(host.features.clipboardImage).toBe(false);
    expect(host.features.clipboardImageWrite).toBe(false);
    expect(host.features.nativeConfirm).toBe(true);
    await expect(host.system.confirm({ message: "¿Seguir?", action: "Seguir" })).resolves.toBe(true);
    expect(onConfirm.mock.calls[0][0]).toMatchObject({ message: "¿Seguir?", action: "Seguir" });

    mocks.isTauriRuntime.mockReturnValue(true);
    const desktop = createCapyHost({ token: TOKEN });
    expect(desktop.features.clipboardImage).toBe(true);
    expect(desktop.features.clipboardImageWrite).toBe(true);
    const png = Promise.resolve(new Blob([new Uint8Array([137, 80])], { type: "image/png" }));
    await desktop.system.clipboard.writeImage(png);
    expect(mocks.writeImage).toHaveBeenCalledWith(png);
    expect(desktop.features.nativeConfirm).toBe(false);
    expect(desktop.lang).toBe("en");
    expect(desktop.system.lang).toBe("en");
    await expect(desktop.system.clipboard.readImage()).resolves.toBeNull();
    mockInvoke({ open_url: () => undefined, note_discard_cached: () => undefined });
    await desktop.system.openUrl("https://example.com");
    await desktop.system.openUrl("http://example.com/a");
    await desktop.system.openUrl("mailto:alice@example.com");
    for (const blocked of ["javascript:alert(1)", "data:text/html,x", "file:///etc/passwd", "cmd:/c calc", "/relative"]) {
      await desktop.system.openUrl(blocked);
    }
    expect(callsOf("open_url").map((call) => call.args.url)).toEqual([
      "https://example.com",
      "http://example.com/a",
      "mailto:alice@example.com",
    ]);
    await desktop.bytes.openCancelled();
    expect(callsOf("note_discard_cached")[0].args).toEqual({ token: TOKEN });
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
