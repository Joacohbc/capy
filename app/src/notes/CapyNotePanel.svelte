<script>
  // Thin capy panel around capynote's reusable NoteEditor: the host moves bytes/history through
  // capy's commands and this shell keeps ViewerShell, dirty tracking and App's panel methods.
  import { NoteEditor } from "capynote-editor";
  import ViewerShell from "@/viewers/ViewerShell.svelte";
  import { createCapyHost } from "@/notes/capyHost.js";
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
    onOpenPath = () => {},
    onPath = () => {},
    onSendToAgent = null,
    onConfirm = null,
    defaultDir = "",
  } = $props();

  let rootEl = $state();
  let dirty = $state(false);
  let pendingSave = null;

  function setDirty(value) {
    dirty = Boolean(value);
    onDirty(dirty);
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
    onOpenPath: (next) => onOpenPath(next),
    onSendToAgent: (markdown) => onSendToAgent?.(markdown),
    onSaveSettled: (ok) => {
      const resolve = pendingSave;
      pendingSave = null;
      resolve?.(Boolean(ok));
    },
  });

  function saveButton() {
    return rootEl?.querySelector(".actions-bar > button:last-of-type") ?? null;
  }

  export function isDirty() {
    return dirty;
  }

  export function saveNow() {
    const button = saveButton();
    if (!button || button.disabled) return Promise.resolve(false);
    return new Promise((resolve) => {
      pendingSave = resolve;
      button.click();
    });
  }

  export function discard() {
    const resolve = pendingSave;
    pendingSave = null;
    resolve?.(false);
    setDirty(false);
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
    style="--capy-note-zoom:{zoom}"
    bind:this={rootEl}
    oninput={() => { if (!dirty) setDirty(true); }}
  >
    <NoteEditor {host} />
  </div>
</ViewerShell>

<style>
  .capy-note { position: absolute; inset: 0; display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .capy-note :global(.note-editor) { flex: 1; min-height: 0; min-width: 0; --cn-note-zoom: var(--capy-note-zoom, 1) !important; }
</style>
