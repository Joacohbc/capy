// CapyHost: the NoteHost bridge between capynote's editor and capy's staging/backend commands
// (.docs/notes.md). It moves bytes and history through the capy-host note commands and never
// touches disk, Tauri or the document model itself.
import * as capynote from "capynote-editor";
import { invoke, isTauriRuntime } from "@/lib/ipc.js";
import { readImage as capyReadImage, readText as capyReadText, writeText as capyWriteText } from "@/lib/clipboard.js";
import { openDialog, saveDialog } from "@/lib/window.js";
import { getLang as getUiLang, t as capyT } from "@/lib/i18n.js";

const { assetBytes, initCore, isCoreReady, open: coreOpen, serializeDocJson, serializeToMarkdown, setLang: setEditorLang } = capynote;

function toBytes(value) {
  if (value instanceof Uint8Array) return value;
  if (value instanceof ArrayBuffer) return new Uint8Array(value);
  if (ArrayBuffer.isView(value)) return new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
  if (Array.isArray(value)) return new Uint8Array(value);
  return new Uint8Array(value ?? []);
}

function encodeText(text) {
  return new TextEncoder().encode(String(text ?? ""));
}

function crc32(bytes) {
  let crc = 0xffffffff;
  for (const byte of bytes) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit += 1) crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
  }
  return (crc ^ 0xffffffff) >>> 0;
}

/** Minimal stored zip for a restored draft; core.open reads it and drafts never need deflate. */
function storedZip(entries) {
  const localParts = [];
  const centralParts = [];
  let offset = 0;
  for (const [name, content] of entries) {
    const nameBytes = encodeText(name);
    const body = typeof content === "string" ? encodeText(content) : toBytes(content);
    const crc = crc32(body);
    const local = new Uint8Array(30 + nameBytes.length);
    const localView = new DataView(local.buffer);
    localView.setUint32(0, 0x04034b50, true);
    localView.setUint16(4, 20, true);
    localView.setUint16(6, 0x0800, true);
    localView.setUint16(12, 0x0021, true);
    localView.setUint32(14, crc, true);
    localView.setUint32(18, body.length, true);
    localView.setUint32(22, body.length, true);
    localView.setUint16(26, nameBytes.length, true);
    local.set(nameBytes, 30);
    localParts.push(local, body);

    const central = new Uint8Array(46 + nameBytes.length);
    const centralView = new DataView(central.buffer);
    centralView.setUint32(0, 0x02014b50, true);
    centralView.setUint16(4, 20, true);
    centralView.setUint16(6, 20, true);
    centralView.setUint16(8, 0x0800, true);
    centralView.setUint16(14, 0x0021, true);
    centralView.setUint32(16, crc, true);
    centralView.setUint32(20, body.length, true);
    centralView.setUint32(24, body.length, true);
    centralView.setUint16(28, nameBytes.length, true);
    centralView.setUint32(42, offset, true);
    central.set(nameBytes, 46);
    centralParts.push(central);
    offset += local.length + body.length;
  }
  const centralSize = centralParts.reduce((total, part) => total + part.length, 0);
  const end = new Uint8Array(22);
  const endView = new DataView(end.buffer);
  endView.setUint32(0, 0x06054b50, true);
  endView.setUint16(8, entries.length, true);
  endView.setUint16(10, entries.length, true);
  endView.setUint32(12, centralSize, true);
  endView.setUint32(16, offset, true);
  const out = new Uint8Array(offset + centralSize + end.length);
  let at = 0;
  for (const part of [...localParts, ...centralParts, end]) {
    out.set(part, at);
    at += part.length;
  }
  return out;
}

function slugifyTitle(title) {
  const cleaned = String(title ?? "")
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 48);
  return cleaned || "note";
}

function normalizeStatus(raw) {
  if (!raw || typeof raw !== "object") {
    return { commits: [], current: null, undo: null, redo: null, total: 0 };
  }
  const commits = Array.isArray(raw.commits)
    ? raw.commits.map((commit) => ({
      id: String(commit?.id ?? commit?.hash ?? ""),
      message: String(commit?.message ?? ""),
      time: Number(commit?.time ?? commit?.at ?? 0) || 0,
      trailers: Array.isArray(commit?.trailers) ? commit.trailers : [],
    }))
    : [];
  return {
    current: raw.current ?? null,
    undo: raw.undo ?? null,
    redo: raw.redo ?? null,
    total: Number.isFinite(raw.total) ? raw.total : commits.length,
    commits,
  };
}

/** Maps hydrated chip ids to their host staged names (blocks and table cells). */
function collectStagedChips(value, out = new Map(), seen = new Set()) {
  if (!value || typeof value !== "object" || seen.has(value)) return out;
  seen.add(value);
  if (Array.isArray(value)) {
    for (const item of value) collectStagedChips(item, out, seen);
    return out;
  }
  if (value.type === "chip" && value.id != null && value.image?.stagedName) {
    out.set(String(value.id), String(value.image.stagedName));
  }
  if (value.type === "table" && Array.isArray(value.rows)) collectStagedChips(value.rows, out, seen);
  if (Array.isArray(value.children)) collectStagedChips(value.children, out, seen);
  if (Array.isArray(value.runs)) collectStagedChips(value.runs, out, seen);
  return out;
}

function serializedChips(blocks) {
  const chips = [];
  const visitRuns = (runs) => {
    for (const node of Array.isArray(runs) ? runs : []) {
      if (node?.type === "chip") chips.push(node);
    }
  };
  const visitBlock = (block) => {
    if (!block || typeof block !== "object") return;
    if (block.type === "chip") {
      chips.push(block);
      return;
    }
    if (block.type === "table") {
      for (const row of Array.isArray(block.rows) ? block.rows : []) {
        for (const cell of Array.isArray(row) ? row : []) visitRuns(cell);
      }
      return;
    }
    visitRuns(block.children ?? block.runs);
  };
  for (const block of Array.isArray(blocks) ? blocks : []) visitBlock(block);
  return chips;
}

/** Prompt markdown (with the {{ASSETS}} placeholder) and its staged/export asset pairs. */
function promptPayload(doc) {
  const markdown = serializeToMarkdown(doc, { imagePathPrefix: "{{ASSETS}}/" });
  const serialized = JSON.parse(serializeDocJson(doc));
  const stagedById = collectStagedChips(doc?.blocks ?? []);
  const assets = [];
  const seen = new Set();
  for (const chip of serializedChips(serialized.blocks)) {
    const stagedName = stagedById.get(String(chip.id));
    const exportName = String(chip.archivePath ?? "").split("/").pop();
    if (!stagedName || !exportName) continue;
    const key = `${stagedName}\0${exportName}`;
    if (seen.has(key)) continue;
    seen.add(key);
    assets.push({ stagedName, exportName });
  }
  return { markdown, assets };
}

export function createCapyHost(options = {}) {
  const {
    token,
    host: remoteHost = null,
    defaultDir = "",
    onDirty = () => {},
    onNotice = () => {},
    onConfirm = null,
    onPath = () => {},
    onSendToAgent = null,
    onSaveSettled = () => {},
    t = capyT,
  } = options;
  let currentPath = options.path ?? "";
  let stageDir = "";
  let meta = "{}";
  let sourceVersion = 3;
  let savedJson = "";
  let historyError = "";
  let draftAssets = [];
  setEditorLang(getUiLang());

  const notice = (message) => onNotice(String(message));

  async function ensureCore() {
    if (!isCoreReady()) await initCore();
  }

  function readClipboardImage() {
    if (!isTauriRuntime()) return Promise.resolve(null);
    return (async () => {
      let image;
      try {
        image = await capyReadImage();
      } catch {
        return null;
      }
      const [{ width, height }, rgba] = await Promise.all([image.size(), image.rgba()]);
      image.close?.();
      if (!width || !height) return null;
      const canvas = document.createElement("canvas");
      canvas.width = width;
      canvas.height = height;
      canvas.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(rgba), width, height), 0, 0);
      const blob = await new Promise((resolve) => canvas.toBlob(resolve, "image/png"));
      return blob ? { blob, type: "image/png", name: "clipboard.png" } : null;
    })();
  }

  function confirmRequest(request) {
    if (typeof onConfirm !== "function") return Promise.resolve(false);
    return new Promise((resolve) => {
      let settled = false;
      const done = (value) => {
        if (settled) return;
        settled = true;
        resolve(value);
      };
      onConfirm({
        message: request?.message ?? "",
        detail: request?.detail ?? "",
        action: request?.action ?? t("Continuar"),
        cancel: () => done(false),
        run: () => done(true),
      });
    });
  }

  async function restoreDraft(draft) {
    const staged = [];
    let docJson = "";
    let markdown = "";
    let title = "";
    let draftMeta = meta;

    if (draft && typeof draft.docJson === "string") {
      docJson = draft.docJson;
      markdown = typeof draft.markdown === "string" ? draft.markdown : "";
      title = draft.title ?? "";
      if (draft.meta !== undefined) draftMeta = typeof draft.meta === "string" ? draft.meta : JSON.stringify(draft.meta ?? {});
      for (const item of Array.isArray(draft.assets) ? draft.assets : []) {
        if (!item?.stagedName || !item?.name) continue;
        const raw = await invoke("file_bytes", { path: `${stageDir}/assets/${item.stagedName}` }).catch(() => null);
        if (!raw) continue;
        staged.push({ exportName: item.name, bytes: toBytes(raw) });
        draftAssets.push(item.stagedName);
      }
    } else {
      // Draft written by capy's previous editor: `doc` is the hydrated document.
      const oldDoc = draft?.doc && typeof draft.doc === "object" ? draft.doc : { title: draft?.title ?? "Untitled Note", blocks: [] };
      docJson = serializeDocJson(oldDoc);
      markdown = serializeToMarkdown(oldDoc, { imagePathPrefix: "assets/" });
      title = draft?.title || oldDoc.title || "";
      if (draft?.meta !== undefined) draftMeta = typeof draft.meta === "string" ? draft.meta : JSON.stringify(draft.meta ?? {});
      const stagedById = collectStagedChips(oldDoc.blocks ?? []);
      for (const chip of serializedChips(JSON.parse(docJson).blocks)) {
        const stagedName = stagedById.get(String(chip.id));
        const exportName = String(chip.archivePath ?? "").split("/").pop();
        if (!stagedName || !exportName) continue;
        const raw = await invoke("file_bytes", { path: `${stageDir}/assets/${stagedName}` }).catch(() => null);
        if (!raw) continue;
        staged.push({ exportName, bytes: toBytes(raw) });
        draftAssets.push(stagedName);
      }
    }

    let metaJson = draftMeta ?? "{}";
    try {
      const parsed = JSON.parse(metaJson);
      if (parsed && typeof parsed === "object") metaJson = JSON.stringify(parsed);
    } catch {
      metaJson = "{}";
    }
    // Drafts are rebuilt as stored zips so restoring never depends on WASM and future-version
    // drafts still open read-only.
    return storedZip([
      ["note.md", markdown],
      ["doc.json", docJson],
      ["meta.json", metaJson],
      ...staged.map((item) => [`assets/${item.exportName}`, item.bytes]),
    ]);
  }

  async function openFile() {
    draftAssets = [];
    historyError = "";
    const opened = await invoke("note_open", { token, path: currentPath, host: remoteHost });
    stageDir = opened?.stageDir ?? "";
    sourceVersion = Number(opened?.sourceVersion) || 3;
    if (opened?.historyError) historyError = String(opened.historyError);
    if (opened?.draft) {
      const draft = typeof opened.draft === "string" ? JSON.parse(opened.draft) : opened.draft;
      if (draft?.meta !== undefined) meta = typeof draft.meta === "string" ? draft.meta : JSON.stringify(draft.meta ?? {});
      else meta = "{}";
      if (draft?.sourceVersion) sourceVersion = Number(draft.sourceVersion) || sourceVersion;
      const bytes = await restoreDraft(draft);
      onDirty(true);
      return { path: currentPath || null, bytes };
    }
    if (!opened?.contents) {
      meta = "{}";
      return null;
    }
    meta = typeof opened.contents.meta === "string" ? opened.contents.meta : "{}";
    sourceVersion = Number(opened.contents.sourceVersion) || sourceVersion;
    savedJson = typeof opened.contents.docJson === "string" ? opened.contents.docJson : "";
    const raw = await invoke("file_bytes", { path: currentPath, host: remoteHost });
    return { path: currentPath || null, bytes: toBytes(raw) };
  }

  async function saveFile(file) {
    let succeeded = false;
    try {
      const packed = toBytes(file?.bytes);
      const requestedPath = file?.path || "";
      const untitled = !currentPath;
      let target = requestedPath || currentPath;
      if (untitled) {
        const defaultPath = defaultDir ? `${defaultDir.replace(/\/+$/, "")}/${requestedPath}` : requestedPath;
        const chosen = await saveDialog({
          title: t("Guardar nota"),
          defaultPath,
          filters: [{ name: t("Nota de capy"), extensions: ["capynote"] }],
        });
        if (!chosen) throw new Error(t("se canceló el guardado"));
        target = /\.capynote$/i.test(chosen) ? chosen : `${chosen}.capynote`;
      }
      await ensureCore();
      const opened = coreOpen(packed);
      const staged = [];
      for (const asset of opened.assets ?? []) {
        const bytes = assetBytes(packed, asset.index);
        const res = await invoke("note_stage_bytes", bytes, { headers: { token, name: asset.name } });
        const stagedName = typeof res === "string" ? res : res?.stagedName;
        if (!stagedName) throw new Error("el backend no devolvió stagedName");
        staged.push({ stagedName, exportName: asset.name });
      }
      const payload = {
        markdown: opened.markdown ?? "",
        docJson: opened.docJson ?? "",
        meta: opened.meta ?? "{}",
        title: opened.title ?? "",
        assets: staged,
      };
      try {
        await invoke("note_save", { token, path: target, payload, host: remoteHost });
      } finally {
        if (staged.length) {
          invoke("note_discard_staged", { token, names: staged.map((item) => item.stagedName) }).catch(() => {});
        }
      }
      if (untitled) {
        currentPath = target;
        onPath(target);
      }
      meta = opened.meta ?? "{}";
      sourceVersion = Number(opened.sourceVersion) || sourceVersion;
      savedJson = opened.docJson ?? "";
      const oldDraftAssets = draftAssets;
      draftAssets = [];
      if (oldDraftAssets.length) {
        invoke("note_discard_staged", { token, names: oldDraftAssets }).catch(() => {});
      }
      onDirty(false);
      succeeded = true;
      return { path: target };
    } finally {
      onSaveSettled(succeeded);
    }
  }

  async function stageAsset({ name, bytes, blob } = {}) {
    let data;
    if (bytes instanceof Uint8Array) data = bytes;
    else if (bytes instanceof ArrayBuffer || ArrayBuffer.isView(bytes) || Array.isArray(bytes)) data = toBytes(bytes);
    else if (blob && typeof blob.arrayBuffer === "function") data = new Uint8Array(await blob.arrayBuffer());
    else data = new Uint8Array();
    const res = await invoke("note_stage_bytes", data, { headers: { token, name } });
    const stagedName = typeof res === "string" ? res : res?.stagedName;
    if (!stagedName) throw new Error("el backend no devolvió stagedName");
    return { stagedName, sizeBytes: Number(res?.sizeBytes) || data.byteLength };
  }

  async function readAsset(stagedName) {
    const raw = await invoke("file_bytes", { path: `${stageDir}/assets/${stagedName}` });
    return toBytes(raw);
  }

  async function pickFile(pickOptions = {}) {
    const picked = await openDialog({
      multiple: pickOptions.multiple ?? true,
      title: pickOptions.title,
      filters: pickOptions.filters,
    }).catch(() => null);
    if (!picked) return [];
    const paths = Array.isArray(picked) ? picked : [picked];
    const files = [];
    for (const path of paths) {
      const raw = await invoke("file_bytes", { path });
      files.push({ name: String(path).split("/").pop() || "image.png", bytes: toBytes(raw) });
    }
    return files;
  }

  async function status() {
    if (historyError) throw new Error(historyError);
    try {
      const raw = await invoke("note_history", { token });
      historyError = "";
      return normalizeStatus(raw);
    } catch (error) {
      historyError = String(error);
      throw error;
    }
  }

  async function checkpoint(request = {}) {
    if (historyError) throw new Error(historyError);
    const assets = Array.isArray(request.assets) ? request.assets : [];
    const staged = [];
    for (const asset of assets) {
      const bytes = asset?.bytes instanceof Uint8Array ? asset.bytes : toBytes(asset?.bytes ?? []);
      const res = await invoke("note_stage_bytes", bytes, { headers: { token, name: asset.name } });
      const stagedName = typeof res === "string" ? res : res?.stagedName;
      if (!stagedName) throw new Error("el backend no devolvió stagedName");
      staged.push({ stagedName, exportName: asset.name });
    }
    const stagedNames = staged.map((item) => item.stagedName);
    const payload = {
      markdown: request.markdown ?? "",
      docJson: request.docJson ?? "",
      meta: meta || "{}",
      title: request.title ?? "",
      assets: staged,
    };
    const draft = JSON.stringify({
      path: currentPath,
      markdown: payload.markdown,
      docJson: payload.docJson,
      title: payload.title,
      meta: payload.meta,
      sourceVersion,
      assets: staged.map((item) => ({ name: item.exportName, stagedName: item.stagedName })),
    });
    let draftSaved = false;
    try {
      await invoke("note_draft", { token, draft });
      draftSaved = true;
    } catch {}
    const previousAssets = draftAssets;
    if (draftSaved) {
      draftAssets = stagedNames;
      if (previousAssets.length) {
        invoke("note_discard_staged", { token, names: previousAssets }).catch(() => {});
      }
    }
    onDirty(payload.docJson !== savedJson);
    try {
      const raw = await invoke("note_checkpoint", { token, payload, message: request.message ?? "Editar" });
      return normalizeStatus(raw);
    } finally {
      if (!draftSaved && stagedNames.length) {
        invoke("note_discard_staged", { token, names: stagedNames }).catch(() => {});
      }
    }
  }

  async function jump(hash) {
    const contents = await invoke("note_jump", { token, hash });
    const assets = [];
    for (const asset of contents?.assets ?? []) {
      if (!asset?.stagedName) continue;
      const raw = await invoke("file_bytes", { path: `${stageDir}/assets/${asset.stagedName}` });
      assets.push({
        name: asset.assetName || String(asset.archivePath ?? "").split("/").pop(),
        bytes: toBytes(raw),
      });
    }
    if (typeof contents?.meta === "string") meta = contents.meta;
    if (Number(contents?.sourceVersion)) sourceVersion = Number(contents.sourceVersion);
    onDirty(true);
    return {
      markdown: contents?.markdown ?? "",
      docJson: contents?.docJson ?? null,
      meta: contents?.meta ?? "{}",
      title: contents?.title ?? "",
      sourceVersion: Number(contents?.sourceVersion) || 3,
      assets,
    };
  }

  async function exportCurrent(context) {
    const doc = context.getDoc();
    const { markdown, assets } = promptPayload(doc);
    return invoke("note_export_prompt", {
      token,
      slug: slugifyTitle(doc?.title),
      markdown,
      assets,
      host: remoteHost,
    });
  }

  const errorMessage = (error) => (error instanceof Error ? error.message : String(error));

  const actions = [
    {
      id: "exportPrompt",
      label: t("Exportar prompt"),
      title: t("Markdown con imágenes para un agente"),
      run: async (context) => {
        try {
          const out = await exportCurrent(context);
          await capyWriteText(out.mdPath);
          notice(t("Ruta copiada: {path}", { path: out.mdPath }));
        } catch (error) {
          notice(t("exportar: {error}", { error: errorMessage(error) }));
        }
      },
    },
    {
      id: "pasteInAgent",
      label: t("Pegar en la terminal de un agente"),
      title: t("Markdown con imágenes para un agente"),
      run: async (context) => {
        try {
          const out = await exportCurrent(context);
          if (typeof onSendToAgent === "function") await onSendToAgent(out.markdown);
          else notice(t("No hay ninguna terminal con un agente"));
        } catch (error) {
          notice(t("exportar: {error}", { error: errorMessage(error) }));
        }
      },
    },
  ];

  const host = {
    bytes: { openFile, saveFile, stageAsset, readAsset, pickFile },
    system: {
      clipboard: {
        readText: () => capyReadText(),
        writeText: (text) => capyWriteText(text),
        readImage: readClipboardImage,
      },
      t: (text, params) => t(text, params),
      notice,
      confirm: confirmRequest,
    },
    features: {
      history: true,
      clipboardImage: isTauriRuntime(),
      nativeConfirm: typeof onConfirm === "function",
    },
    history: { status, checkpoint, jump },
    actions,
    // Capynote's editor also accepts the translator/notice/confirm at the root.
    t: (text, params) => t(text, params),
    notice,
    confirm: confirmRequest,
    get stageDir() {
      return stageDir;
    },
  };
  return host;
}
