<script>
  // Thin capy panel around capynote's reusable NoteEditor: the host moves bytes/history through
  // capy's commands and this shell keeps ViewerShell, dirty tracking and App's panel methods.
  import { onDestroy, onMount } from "svelte";
  import { NoteEditor } from "capynote-editor";
  import ViewerShell from "@/viewers/ViewerShell.svelte";
  import { createCapyHost } from "@/notes/capyHost.js";
  import { invoke } from "@/lib/ipc.js";
  import { getCurrentWebview } from "@/lib/window.js";
  import { t } from "@/lib/i18n.js";

  let {
    panelId,
    path,
    remoteHost = null,
    relativePath = path,
    controls = null,
    zoom = 1,
    onDirty = () => {},
    onFocusRequest = () => {},
    onNotice = () => {},
    onPath = () => {},
    onSendToAgent = null,
    onConfirm = null,
    defaultDir = "",
  } = $props();

  let rootEl = $state();
  let editorRef = $state();
  let dirty = $state(false);
  let discarded = false;
  let stopDrop = null;

  function setDirty(value) {
    const next = Boolean(value);
    if (dirty === next) return;
    dirty = next;
    onDirty(next);
  }

  const host = createCapyHost({
    token: panelId,
    path: path ?? "",
    remoteHost,
    defaultDir,
    onDirty: (value) => setDirty(value),
    onNotice: (text) => onNotice(text),
    onConfirm: (request) => onConfirm?.(request),
    onPath: (next) => onPath(next),
    onSendToAgent: (markdown) => onSendToAgent?.(markdown),
  });

  export function isDirty() {
    if (discarded) return false;
    return editorRef?.isDirty?.() ?? dirty;
  }

  export async function saveNow() {
    if (!editorRef) return false;
    try {
      const result = await editorRef.saveNow();
      return !result?.cancelled;
    } catch {
      // NoteEditor.saveNow already showed the error notice; keep the panel open.
      return false;
    }
  }

  export async function discard() {
    discarded = true;
    setDirty(false);
    await editorRef?.discard?.();
  }

  export function focusColumnResize() {
    const handles = [...(rootEl?.querySelectorAll(".doc table .col-resize") ?? [])];
    if (!handles.length) {
      onNotice(t("No hay tablas visibles"));
      return false;
    }
    const visible = handles.find((handle) => {
      const rect = handle.closest("table")?.getBoundingClientRect?.();
      return rect && rect.width > 0 && rect.height > 0;
    }) ?? handles[0];
    visible.focus?.({ preventScroll: true });
    return true;
  }

  async function insertPaths(paths, hostForPaths = null) {
    const files = [];
    for (const raw of paths ?? []) {
      if (!raw) continue;
      try {
        const bytes = await invoke("note_media_bytes", { path: raw, host: hostForPaths });
        files.push({ path: raw, name: String(raw).split("/").pop() || "image.png", bytes: bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes) });
      } catch (error) {
        onNotice(String(error));
      }
    }
    if (files.length) await editorRef?.insertFiles?.(files);
  }

  function onPanelDrop(e) {
    const internal = e.dataTransfer?.getData?.("text/x-capy-path");
    if (!internal) return;
    e.preventDefault();
    e.stopPropagation();
    void insertPaths(internal.split("\n").filter(Boolean), remoteHost);
  }

  function onPanelDragOver(e) {
    if ([...(e.dataTransfer?.types ?? [])].includes("text/x-capy-path")) e.preventDefault();
  }

  onMount(() => {
    Promise.resolve(getCurrentWebview()?.onDragDropEvent?.((event) => {
      const payload = event?.payload ?? event;
      if (payload?.type !== "drop" || !rootEl || !payload.paths?.length) return;
      const scale = window.devicePixelRatio || 1;
      const x = payload.position.x / scale;
      const y = payload.position.y / scale;
      const rect = rootEl.getBoundingClientRect();
      if (x < rect.left || x > rect.right || y < rect.top || y > rect.bottom) return;
      void insertPaths(payload.paths, null);
    })).then((stop) => {
      if (typeof stop === "function") stopDrop = stop;
    }).catch(() => {});
  });

  onDestroy(() => {
    stopDrop?.();
    stopDrop = null;
  });
</script>

<ViewerShell
  path={path || t("sin-titulo.capynote")}
  relativePath={!path ? t("Nota sin guardar") : relativePath}
  {onFocusRequest}
  {controls}
  info={!path ? t("solo en memoria · Ctrl+S para guardar") : dirty ? "●" : ""}
>
  <div
    class="capy-note"
    role="region"
    aria-label={relativePath}
    style="--capy-note-zoom:{zoom}"
    bind:this={rootEl}
    ondragover={onPanelDragOver}
    ondrop={onPanelDrop}
  >
    <NoteEditor bind:this={editorRef} {host} onDirtyChange={(value) => setDirty(value)} />
  </div>
</ViewerShell>

<style>
  .capy-note { position: absolute; inset: 0; display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .capy-note :global(.note-editor) { flex: 1; min-height: 0; min-width: 0; --cn-note-zoom: var(--capy-note-zoom, 1) !important; }
</style>
