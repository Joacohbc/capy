// CapyHost: the NoteHost bridge between carpinote's editor and capy's staging/backend commands
// (.docs/notes.md). It moves bytes and history through the capy-host note commands and never
// touches disk, Tauri or the document model itself.
import * as carpinote from "carpinote-editor";
import { invoke, isTauriRuntime } from "@/lib/ipc.js";
import { canWriteImage, readImage as capyReadImage, readText as capyReadText, writeImage as capyWriteImage, writeText as capyWriteText } from "@/lib/clipboard.js";
import { openDialog, saveDialog } from "@/lib/window.js";
import { openLink } from "@/lib/links.js";
import { getLang as getUiLang, t as capyT } from "@/lib/i18n.js";
import { draftTokenFor } from "@/notes/draftTokens.js";

export { draftTokenFor, draftTokenForNotePanel, draftTokenToClear } from "@/notes/draftTokens.js";

const { assetBytes, initCore, isCoreReady, open: coreOpen, serializeDocJson, serializeToMarkdown, setLang: setEditorLang, t: editorT } = carpinote;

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

function basename(path) {
  return String(path ?? "").split("/").pop() ?? "";
}

function stripOrdinal(name) {
  return String(name ?? "").replace(/^\d{2}-/, "");
}

const RESERVED_STEM = /^(con|prn|aux|nul|conin\$|conout\$|com[1-9]|lpt[1-9])$/i;

/** Mirrors carpinote's `safeStagedComponent`: safe characters and no trailing dots or spaces. */
function safeStagedComponent(name) {
  const cleaned = String(name ?? "")
    .replace(/[^A-Za-z0-9._-]/gu, "_")
    .replace(/[. ]+$/g, "");
  return cleaned || "asset";
}

/** A safe staged component that is also accepted by the backend's plain-name check. */
function plainStagedName(name) {
  let safe = safeStagedComponent(name).replace(/^\.+/, "");
  const stem = safe.split(".")[0] ?? "";
  if (!safe || safe.endsWith(".") || RESERVED_STEM.test(stem)) {
    const tail = safe.replace(/\.+$/, "") || "asset";
    safe = `asset-${tail}`;
  }
  return safe;
}

function untitledDraftToken(sequence, panelToken) {
  const suffix = String(panelToken ?? "session").replace(/[^A-Za-z0-9_-]/g, "-").slice(0, 80);
  return `draft-u-${sequence}-${suffix}`;
}

function isAllowedUrl(url) {
  try {
    return ["http:", "https:", "mailto:"].includes(new URL(String(url)).protocol);
  } catch {
    return false;
  }
}

function slugifyTitle(title) {
  return String(title ?? "")
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 48);
}

function formatSize(bytes) {
  const value = Number(bytes) || 0;
  if (value >= 1048576) return `${(value / 1048576).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(value / 1024))} KB`;
}

function inspectRequestFor(info, t) {
  const detail = [
    t("Archivos: {n}", { n: info?.entries ?? 0 }),
    t("Comprimido: {size}", { size: formatSize(info?.compressedBytes) }),
    t("Descomprimido: {size}", { size: formatSize(info?.uncompressedBytes) }),
    info?.largest?.name
      ? t("Archivo más grande: {name} ({size})", { name: info.largest.name, size: formatSize(info.largest.bytes) })
      : "",
    ...(info?.warnings ?? []),
  ].filter(Boolean).join("\n");
  return {
    kind: "inspect",
    message: t("La nota supera umbrales de aviso"),
    detail,
    action: t("Abrir igual"),
    cancel: t("Cancelar"),
  };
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

/** Hydrated chip identity from the document model: id → main staged name and associated files. */
function collectChips(value, out = new Map(), seen = new Set()) {
  if (!value || typeof value !== "object" || seen.has(value)) return out;
  seen.add(value);
  if (Array.isArray(value)) {
    for (const item of value) collectChips(item, out, seen);
    return out;
  }
  if (value.type === "chip" && value.id != null && value.image?.stagedName) {
    out.set(String(value.id), {
      stagedName: String(value.image.stagedName),
      assetName: String(value.image.assetName ?? ""),
    });
  }
  if (value.type === "table" && Array.isArray(value.rows)) collectChips(value.rows, out, seen);
  if (Array.isArray(value.children)) collectChips(value.children, out, seen);
  if (Array.isArray(value.runs)) collectChips(value.runs, out, seen);
  return out;
}

function collectHydratedChipFiles(value, out = new Map(), seen = new Set()) {
  if (!value || typeof value !== "object" || seen.has(value)) return out;
  seen.add(value);
  if (Array.isArray(value)) {
    for (const item of value) collectHydratedChipFiles(item, out, seen);
    return out;
  }
  if (value.type === "chip" && value.id != null) {
    const main = value.image?.stagedName ?? value.stagedName ?? "";
    const files = value.image?.files ?? value.files ?? [];
    out.set(String(value.id), {
      stagedName: String(main || ""),
      files: (Array.isArray(files) ? files : []).map((file) => String(file?.stagedName ?? "")),
    });
  }
  if (value.type === "table" && Array.isArray(value.rows)) collectHydratedChipFiles(value.rows, out, seen);
  if (Array.isArray(value.children)) collectHydratedChipFiles(value.children, out, seen);
  if (Array.isArray(value.runs)) collectHydratedChipFiles(value.runs, out, seen);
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

function docChipAssets(docJson) {
  const out = [];
  let parsed;
  try { parsed = JSON.parse(docJson); } catch { return out; }
  const visitObject = (object) => {
    if (!object || typeof object !== "object") return;
    if (object.type === "chip" || object.type === "image") {
      out.push({ archivePath: object.archivePath, assetName: object.assetName ?? object.name ?? "" });
      for (const file of Array.isArray(object.files) ? object.files : []) {
        out.push({ archivePath: file?.archivePath, assetName: file?.assetName ?? "" });
      }
    }
  };
  const visitRuns = (runs) => {
    for (const node of Array.isArray(runs) ? runs : []) visitObject(node);
  };
  for (const block of Array.isArray(parsed?.blocks) ? parsed.blocks : []) {
    if (!block || typeof block !== "object") continue;
    if (block.type === "table" && Array.isArray(block.rows)) {
      for (const row of block.rows) {
        for (const cell of Array.isArray(row) ? row : []) visitRuns(cell);
      }
      continue;
    }
    if (block.type === "chip" || block.type === "image") {
      visitObject(block);
      continue;
    }
    visitRuns(block.children ?? block.runs);
  }
  return out;
}

function minimalDocJson() {
  return JSON.stringify({ version: 3, title: "", blocks: [] });
}

/** Of the file behind a draft that does not tell it: no file has it, so saving asks first. */
const UNKNOWN_VERSION = "unknown";

export function createCapyHost(options = {}) {
  const {
    token,
    remoteHost: passedRemoteHost = options.host ?? null,
    defaultDir = "",
    onDirty = () => {},
    onNotice = () => {},
    onConfirm = null,
    onPath = () => {},
    onSendToAgent = null,
    onSaveSettled = () => {},
    t: translate = capyT,
  } = options;
  /** The texts that capy does not translate come from the dictionary of the editor. */
  const t = (text, params) => (translate(text) === text ? editorT(text, params) : translate(text, params));
  const remoteHost = passedRemoteHost;
  let currentPath = options.path ?? "";
  let stageDir = "";
  let meta = "{}";
  let sourceVersion = 3;
  /** What the file said when it was read or saved; null: nobody else could have changed it. */
  let diskVersion = null;
  /** The same, but `diskVersion` is the one of a recovered draft while the user goes on with it. */
  let knownVersion = null;
  let savedJson = "";
  let savedDocJson = "";
  let savedMarkdown = "";
  let savedMeta = "{}";
  let openHistoryError = "";
  let historyError = "";
  let aliases = new Map();
  let knownStaging = new Set();
  let suppressInspectConfirm = null;
  let untitledSequence = 0;
  let draftToken = currentPath ? draftTokenFor(currentPath, remoteHost) : untitledDraftToken((untitledSequence += 1), token);
  let draftPersisted = new Set();
  let draftQueue = Promise.resolve();
  setEditorLang(getUiLang());

  const notice = (message) => onNotice(String(message));

  async function ensureCore() {
    if (!isCoreReady()) await initCore();
  }

  function registerStaged(stagedName, details = {}) {
    if (!stagedName) return;
    knownStaging.add(stagedName);
    const keys = [stagedName, details.exportName, details.name, details.assetName];
    if (details.archivePath) keys.push(basename(details.archivePath), details.archivePath);
    for (const key of keys) {
      if (!key) continue;
      aliases.set(String(key), stagedName);
      const stripped = stripOrdinal(key);
      if (stripped) aliases.set(stripped, stagedName);
    }
  }

  function resolveStagedName(descriptor, hint = "") {
    const tries = [];
    if (descriptor) {
      tries.push(descriptor);
      const withoutEditorPrefix = String(descriptor).replace(/^(?:load|jump)-\d+-/, "");
      tries.push(withoutEditorPrefix, stripOrdinal(withoutEditorPrefix));
    }
    if (hint) tries.push(hint, stripOrdinal(hint));
    for (const candidate of tries) {
      if (!candidate) continue;
      if (knownStaging.has(candidate)) return candidate;
      if (aliases.has(candidate)) return aliases.get(candidate);
    }
    return "";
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
    if (suppressInspectConfirm && request?.kind === "inspect" && request?.detail === suppressInspectConfirm.detail && request?.message === suppressInspectConfirm.message) {
      suppressInspectConfirm = null;
      return Promise.resolve(true);
    }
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

  function askInspectConfirm(request) {
    if (typeof onConfirm !== "function") return Promise.resolve(true);
    return confirmRequest(request);
  }

  function parseDraft(value) {
    if (!value) return null;
    if (typeof value === "string") {
      try { return JSON.parse(value); } catch { return null; }
    }
    return typeof value === "object" ? value : null;
  }

  function oldDraftToSnapshot(draft) {
    const oldDoc = draft?.doc && typeof draft.doc === "object" ? draft.doc : { title: draft?.title ?? "Untitled Note", blocks: [] };
    const docJson = serializeDocJson(oldDoc);
    const serialized = JSON.parse(docJson);
    const hydrated = collectHydratedChipFiles(oldDoc.blocks ?? []);
    const assets = [];
    const seen = new Set();
    for (const chip of serializedChips(serialized.blocks)) {
      const info = hydrated.get(String(chip.id));
      if (!info) continue;
      const mainExport = basename(chip.archivePath);
      if (mainExport && info.stagedName) {
        const key = `${mainExport}\0${info.stagedName}`;
        if (!seen.has(key)) { seen.add(key); assets.push({ name: mainExport, stagedName: info.stagedName }); }
      }
      const files = Array.isArray(chip.files) ? chip.files : [];
      for (let index = 0; index < files.length; index += 1) {
        const exportName = basename(files[index]?.archivePath);
        const stagedName = info.files?.[index] ?? "";
        if (!exportName || !stagedName) continue;
        const key = `${exportName}\0${stagedName}`;
        if (!seen.has(key)) { seen.add(key); assets.push({ name: exportName, stagedName }); }
      }
    }
    const oldSaved = typeof draft?.savedJson === "string" && draft.savedJson.trim() ? draft.savedJson : "";
    let savedPreview = "";
    if (oldSaved) {
      try {
        const parsed = JSON.parse(oldSaved);
        if (parsed && typeof parsed === "object") savedPreview = oldSaved;
      } catch {}
    }
    const snapshot = {
      version: 1,
      title: String(draft?.title ?? oldDoc.title ?? ""),
      docJson,
      meta: typeof draft?.meta === "string" ? draft.meta : JSON.stringify(draft?.meta ?? {}),
      sourceVersion,
      path: currentPath,
      capy: {
        saved: { docJson: savedPreview, markdown: "" },
        assets,
      },
    };
    return snapshot;
  }

  function enqueueDraft(task) {
    const next = draftQueue.then(task, task);
    draftQueue = next.catch(() => {});
    return next;
  }

  async function writeDraft(snapshot, assets = []) {
    return enqueueDraft(async () => {
      const targetToken = draftToken;
      if (snapshot === null || snapshot === undefined) {
        await invoke("note_draft", { token: targetToken, draft: null });
        draftPersisted = new Set();
        return;
      }
      const persisted = draftPersisted;
      for (const asset of Array.isArray(assets) ? assets : []) {
        const key = asset?.key;
        if (!key || persisted.has(key)) continue;
        let bytes;
        if (asset.bytes instanceof Uint8Array || ArrayBuffer.isView(asset.bytes) || asset.bytes instanceof ArrayBuffer) {
          bytes = toBytes(asset.bytes);
        } else {
          const source = asset.stagedName ?? key;
          bytes = toBytes(await invoke("note_asset_bytes", { token, name: source }));
        }
        await invoke("note_draft_asset_save", bytes, { headers: { token: targetToken, name: key } });
        persisted.add(key);
      }
      await invoke("note_draft", { token: targetToken, draft: String(snapshot) });
    });
  }

  /** What is saved from a draft replaces the version it was made from, and nothing newer without asking. */
  async function readDraft() {
    const raw = await invoke("note_draft_read", { token: draftToken });
    const base = raw && diskVersion ? parseDraft(raw)?.fileVersion : null;
    if (base) diskVersion = base;
    return raw;
  }

  async function restoreDraftAsset({ key, name } = {}) {
    if (!key) return null;
    const raw = await invoke("note_draft_asset_read", { token: draftToken, name: key });
    const staged = await stageAsset({ name: plainStagedName(name ?? key), bytes: toBytes(raw) });
    return staged;
  }

  function uniqueDraftAssetKey(stagedName, index, used) {
    const base = plainStagedName(stagedName || `asset-${index}`);
    let candidate = base;
    let suffix = 1;
    while (used.has(candidate)) {
      candidate = `asset-${suffix}-${base}`;
      suffix += 1;
    }
    used.add(candidate);
    return candidate;
  }

  /**
   * Migrates a legacy staging draft (round-1 snapshot with `docJson` or the older `doc` model) to
   * the v2 draft persisted under `draftToken`, saving durable draft assets and clearing the stale
   * staging draft once the snapshot is written. Returns the stored base archive bytes.
   */
  async function restoreDraftArchive(draft) {
    let snapshot = draft;
    if (typeof draft?.docJson !== "string") {
      snapshot = oldDraftToSnapshot(draft);
    } else if (!snapshot.capy || typeof snapshot.capy !== "object") {
      snapshot = {
        ...snapshot,
        version: snapshot.version ?? 1,
        path: currentPath,
        capy: {
          saved: { docJson: "", markdown: "", meta: "" },
          assets: Array.isArray(draft.assets) ? draft.assets : [],
        },
      };
    }
    const capy = snapshot.capy && typeof snapshot.capy === "object" ? snapshot.capy : {};
    const saved = capy.saved && typeof capy.saved === "object" ? capy.saved : {};
    savedDocJson = typeof saved.docJson === "string" ? saved.docJson : "";
    savedMarkdown = typeof saved.markdown === "string" ? saved.markdown : "";
    savedMeta = typeof saved.meta === "string" && saved.meta.trim() ? saved.meta : "";
    savedJson = savedDocJson;
    meta = typeof snapshot.meta === "string" ? snapshot.meta : JSON.stringify(snapshot.meta ?? {});
    if (snapshot.sourceVersion != null && Number.isFinite(Number(snapshot.sourceVersion))) {
      sourceVersion = Number(snapshot.sourceVersion) || sourceVersion;
    }
    const legacyAssets = Array.isArray(capy.assets) && capy.assets.length
      ? capy.assets
      : (Array.isArray(draft?.assets) ? draft.assets : []);
    const entries = [];
    const descriptors = [];
    const savedKeys = [];
    const usedKeys = new Set();
    let migrationComplete = true;
    for (const item of legacyAssets) {
      if (!item?.stagedName || !item?.name) continue;
      const raw = await invoke("note_asset_bytes", { token, name: item.stagedName }).catch(() => null);
      if (!raw) continue;
      const bytes = toBytes(raw);
      entries.push([`assets/${item.name}`, bytes]);
      registerStaged(item.stagedName, { name: item.name, exportName: item.name });
      const key = uniqueDraftAssetKey(item.stagedName, descriptors.length, usedKeys);
      try {
        await invoke("note_draft_asset_save", bytes, { headers: { token: draftToken, name: key } });
      } catch {
        migrationComplete = false;
      }
      descriptors.push({ exportName: item.name, kind: "host", assetName: item.name, key, sizeBytes: bytes.byteLength });
      savedKeys.push(key);
    }
    const savedDoc = savedDocJson || minimalDocJson();
    const storedMeta = savedMeta || meta || "{}";
    const bytes = storedZip([
      ["note.md", savedMarkdown],
      ["doc.json", savedDoc],
      ["meta.json", storedMeta],
      ...entries,
    ]);
    if (migrationComplete) {
      const v2 = {
        version: 2,
        title: String(snapshot.title ?? ""),
        docJson: snapshot.docJson,
        meta: typeof snapshot.meta === "string" ? snapshot.meta : JSON.stringify(snapshot.meta ?? {}),
        sourceVersion: Number(snapshot.sourceVersion) || sourceVersion,
        fileVersion: UNKNOWN_VERSION,
        assets: descriptors,
      };
      try {
        await enqueueDraft(async () => {
          await invoke("note_draft", { token: draftToken, draft: JSON.stringify(v2) });
        });
        draftPersisted = new Set(savedKeys);
        await invoke("note_clear_staging_draft", { token }).catch(() => {});
      } catch {}
    }
    return bytes;
  }

  async function openFile() {
    aliases = new Map();
    knownStaging = new Set();
    suppressInspectConfirm = null;
    openHistoryError = "";
    historyError = "";
    if (currentPath) {
      const info = await invoke("note_inspect", { token, path: currentPath, host: remoteHost }).catch(() => null);
      if (info?.warnings?.length) {
        const request = inspectRequestFor(info, t);
        if (!(await askInspectConfirm(request))) {
          await invoke("note_discard_cached", { token }).catch(() => {});
          throw new Error(t("Se canceló la apertura de la nota."));
        }
        if (typeof onConfirm === "function") suppressInspectConfirm = request;
      }
    }
    const opened = await invoke("note_open", { token, path: currentPath, host: remoteHost });
    stageDir = opened?.stageDir ?? "";
    sourceVersion = Number(opened?.sourceVersion) || 3;
    knownVersion = diskVersion = opened?.version ?? null;
    if (opened?.historyError) openHistoryError = String(opened.historyError);
    if (opened?.draft) {
      const draft = parseDraft(opened.draft);
      if (!draft) throw new Error(t("borrador inválido"));
      knownVersion = diskVersion = UNKNOWN_VERSION;
      const bytes = await restoreDraftArchive(draft);
      onDirty(true);
      return { path: currentPath || null, bytes };
    }
    if (!opened?.contents) {
      meta = "{}";
      savedJson = "";
      savedDocJson = "";
      savedMarkdown = "";
      savedMeta = "{}";
      return null;
    }
    meta = typeof opened.contents.meta === "string" ? opened.contents.meta : "{}";
    sourceVersion = Number(opened.contents.sourceVersion) || sourceVersion;
    savedJson = typeof opened.contents.docJson === "string" ? opened.contents.docJson : "";
    savedDocJson = savedJson;
    savedMarkdown = typeof opened.contents.markdown === "string" ? opened.contents.markdown : "";
    savedMeta = meta || "{}";
    for (const asset of Array.isArray(opened.contents.assets) ? opened.contents.assets : []) {
      registerStaged(asset?.stagedName, asset);
    }
    const raw = await invoke("note_archive_bytes", { token });
    return { path: currentPath || null, bytes: toBytes(raw), version: knownVersion ?? undefined };
  }

  const conflictRequest = (isKept) => ({
    message: t("La nota cambió en el disco"),
    detail: isKept
      ? t("Un agente u otra ventana la guardó mientras la editabas. Si guardas la tuya, la otra queda en el historial de la memoria.")
      : t("Otro programa la guardó mientras la editabas. Si guardas la tuya, lo que cambió se pierde."),
    action: t("Guardar la mía"),
  });

  async function saveFile(file) {
    let succeeded = false;
    try {
      const packed = toBytes(file?.bytes);
      const requestedPath = file?.path || "";
      const untitled = !currentPath;
      const asNew = !untitled && !requestedPath;
      const previousDraftToken = draftToken;
      let target = requestedPath || currentPath;
      if (untitled || asNew) {
        const suggestion = file?.suggestedName || requestedPath || basename(currentPath) || t("sin-titulo.carpi");
        const defaultPath = defaultDir ? `${defaultDir.replace(/\/+$/, "")}/${suggestion}` : suggestion;
        const chosen = await saveDialog({
          title: t("Guardar nota"),
          defaultPath,
          filters: [{ name: t("Nota de capy"), extensions: ["carpi", "capynote"] }],
        });
        if (!chosen) return { cancelled: true };
        target = /\.(carpi|capynote)$/i.test(chosen) ? chosen : `${chosen}.carpi`;
      }
      await ensureCore();
      const opened = coreOpen(packed);
      const staged = [];
      for (const asset of opened.assets ?? []) {
        const bytes = assetBytes(packed, asset.index);
        const res = await invoke("note_stage_bytes", bytes, { headers: { token, name: asset.name } });
        const stagedName = typeof res === "string" ? res : res?.stagedName;
        if (!stagedName) throw new Error(t("el backend no devolvió stagedName"));
        staged.push({ stagedName, exportName: asset.name });
      }
      const payload = {
        markdown: opened.markdown ?? "",
        docJson: opened.docJson ?? "",
        meta: opened.meta ?? "{}",
        title: opened.title ?? "",
        assets: staged,
      };
      let statusRaw;
      try {
        let expected = target === currentPath ? diskVersion : null;
        while ((statusRaw = await invoke("note_save", { token, path: target, payload, host: remoteHost, expected }))?.conflict) {
          if (!(await confirmRequest(conflictRequest(statusRaw.kept)))) return { cancelled: true };
          expected = statusRaw.version;
        }
        knownVersion = diskVersion = statusRaw?.version ?? null;
      } finally {
        if (staged.length) {
          invoke("note_discard_staged", { token, names: staged.map((item) => item.stagedName) }).catch(() => {});
        }
      }
      if (target !== currentPath) {
        currentPath = target;
        onPath(target);
      }
      const nextDraftToken = draftTokenFor(currentPath, remoteHost);
      if (nextDraftToken !== previousDraftToken) {
        await enqueueDraft(async () => {
          await invoke("note_draft", { token: previousDraftToken, draft: null }).catch(() => {});
          draftToken = nextDraftToken;
          draftPersisted = new Set();
        }).catch(() => {});
      }
      meta = opened.meta ?? "{}";
      sourceVersion = Number(opened.sourceVersion) || sourceVersion;
      savedJson = opened.docJson ?? "";
      savedDocJson = savedJson;
      savedMarkdown = opened.markdown ?? "";
      savedMeta = opened.meta ?? "{}";
      onDirty(false);
      succeeded = true;
      const result = { path: target, version: diskVersion };
      if (statusRaw) result.history = normalizeStatus(statusRaw);
      return result;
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
    const stagingName = plainStagedName(name ?? "asset");
    const res = await invoke("note_stage_bytes", data, { headers: { token, name: stagingName } });
    const stagedName = typeof res === "string" ? res : res?.stagedName;
    if (!stagedName) throw new Error(t("el backend no devolvió stagedName"));
    registerStaged(stagedName, { name });
    return { stagedName, sizeBytes: Number(res?.sizeBytes) || data.byteLength };
  }

  async function readAsset(stagedName) {
    const raw = await invoke("note_asset_bytes", { token, name: stagedName });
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
      const raw = await invoke("note_media_bytes", { path, host: null });
      files.push({ name: String(path).split("/").pop() || "image.png", bytes: toBytes(raw) });
    }
    return files;
  }

  async function status() {
    if (openHistoryError) throw new Error(openHistoryError);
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
    if (openHistoryError) throw new Error(openHistoryError);
    const assets = Array.isArray(request.assets) ? request.assets : [];
    const staged = [];
    for (const asset of assets) {
      const exportName = asset?.name ?? asset?.exportName ?? "";
      const descriptor = asset?.stagedName ?? asset?.name ?? "";
      let stagedName = resolveStagedName(descriptor, exportName);
      if (!stagedName && asset?.bytes) {
        const bytes = asset.bytes instanceof Uint8Array ? asset.bytes : toBytes(asset.bytes);
        if (bytes.byteLength) {
          const res = await invoke("note_stage_bytes", bytes, { headers: { token, name: exportName || asset.name } });
          stagedName = typeof res === "string" ? res : res?.stagedName;
          if (!stagedName) throw new Error(t("el backend no devolvió stagedName"));
          registerStaged(stagedName, { name: exportName, exportName });
        }
      }
      if (!stagedName) throw new Error(t("el backend no devolvió stagedName"));
      staged.push({ stagedName, exportName });
    }
    const payload = {
      markdown: request.markdown ?? "",
      docJson: request.docJson ?? "",
      meta: meta || "{}",
      title: request.title ?? "",
      assets: staged,
      trailers: Array.isArray(request.trailers) ? request.trailers : [],
    };
    onDirty(payload.docJson !== savedJson);
    const raw = await invoke("note_checkpoint", { token, payload, message: request.message ?? "Editar" });
    historyError = "";
    return normalizeStatus(raw);
  }

  async function jump(hash) {
    const contents = await invoke("note_jump", { token, hash });
    const assets = [];
    for (const asset of contents?.assets ?? []) {
      if (!asset?.stagedName) continue;
      const raw = await invoke("note_asset_bytes", { token, name: asset.stagedName });
      const name = asset.assetName || basename(asset.archivePath);
      registerStaged(asset.stagedName, { ...asset, name, assetName: name });
      assets.push({ name, stagedName: asset.stagedName, bytes: toBytes(raw) });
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

  function promptPayload(doc) {
    const markdown = serializeToMarkdown(doc, { imagePathPrefix: "{{ASSETS}}/" });
    const serialized = JSON.parse(serializeDocJson(doc));
    const chipsById = collectChips(doc?.blocks ?? []);
    const assets = [];
    const seen = new Set();
    for (const chip of serializedChips(serialized.blocks)) {
      const info = chipsById.get(String(chip.id));
      const exportName = basename(chip.archivePath);
      const stagedName = resolveStagedName(info?.stagedName ?? "", chip.assetName ?? info?.assetName ?? "");
      if (!stagedName || !exportName) continue;
      const key = `${stagedName}\0${exportName}`;
      if (seen.has(key)) continue;
      seen.add(key);
      assets.push({ stagedName, exportName });
    }
    return { markdown, assets };
  }

  function exportSelection(markdown, assets = []) {
    let out = String(markdown ?? "");
    if (!stageDir || !Array.isArray(assets) || !assets.length) return out;
    const assetsRoot = `${stageDir.replace(/\/+$/, "")}/assets`;
    for (const asset of assets) {
      const exportName = asset?.exportName ?? asset?.name;
      if (!exportName) continue;
      const stagedName = resolveStagedName(asset?.stagedName ?? "", exportName);
      if (!stagedName) continue;
      out = out.split(`assets/${exportName}`).join(`${assetsRoot}/${stagedName}`);
    }
    return out;
  }

  async function exportCurrent(context) {
    const doc = context.getDoc();
    const { markdown, assets } = promptPayload(doc);
    return invoke("note_export_prompt", {
      token,
      slug: slugifyTitle(doc?.title) || "note",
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

  const drafts = {
    write: (snapshot, assets = []) => {
      if (snapshot == null) diskVersion = knownVersion;
      return writeDraft(snapshot, assets);
    },
    read: readDraft,
    restoreAsset: (descriptor) => restoreDraftAsset(descriptor),
  };

  const openCancelled = () => invoke("note_discard_cached", { token }).catch(() => {});

  const host = {
    bytes: { openFile, saveFile, stageAsset, readAsset, pickFile, openCancelled },
    drafts,
    system: {
      clipboard: {
        readText: () => capyReadText(),
        writeText: (text) => capyWriteText(text),
        readImage: readClipboardImage,
        writeImage: capyWriteImage,
      },
      t: (text, params) => t(text, params),
      lang: getUiLang(),
      notice,
      confirm: confirmRequest,
      openUrl: (url) => (isAllowedUrl(url) ? openLink(url) : Promise.resolve()),
      openCancelled,
      defaultFilename: (title) => `${slugifyTitle(title) || t("sin-titulo")}.carpi`,
      exportSelection,
    },
    features: {
      history: true,
      clipboardImage: isTauriRuntime(),
      clipboardImageWrite: canWriteImage(),
      nativeConfirm: typeof onConfirm === "function",
    },
    history: { status, checkpoint, jump },
    actions,
    lang: getUiLang(),
    // The editor also accepts the translator/notice/confirm at the root.
    t: (text, params) => t(text, params),
    notice,
    confirm: confirmRequest,
    get stageDir() {
      return stageDir;
    },
  };
  return host;
}
