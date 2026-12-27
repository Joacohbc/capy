<script>
  // capy's own folder picker, the same for this machine and SSH hosts: browses with the
  // explorer's tree through `fs_list`, so a remote host needs nothing besides its worker.
  import { onMount, untrack } from "svelte";
  import FolderTree from "@/explorer/FolderTree.svelte";
  import { parentOf, resolveDir, spaceNameFor, tildify } from "@/explorer/tree.js";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";

  let { title, host = null, home = "/", start = null, action = t("Abrir"), iconsReady = true, onPick = () => {}, onClose = () => {} } = $props();

  // The picker opens once per request: later prop changes do not move it.
  const initial = untrack(() => ({ dir: start || home || "/", home }));
  let root = $state(initial.dir);
  let typed = $state(tildify(initial.dir, initial.home));
  let selected = $state(null);
  let showHidden = $state(false);
  let error = $state("");
  let tree;

  const target = $derived(selected ?? root);

  function go(dir) {
    root = dir;
    typed = tildify(dir, home);
    tree?.focus();
  }

  function pick() {
    if (!error || selected) onPick(target);
  }

  function onKeyDown(e) {
    if (e.key === "Escape") { e.preventDefault(); onClose(); }
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); pick(); }
  }

  onMount(() => tree?.focus());
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="backdrop" onmousedown={onClose} onkeydown={onKeyDown}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={title} tabindex="-1" onmousedown={(e) => e.stopPropagation()}>
    <header>
      <span class="title">{title}</span>
      {#if host}<span class="host" title={t("Carpeta en {host}", { host })}><Icon name="server" size={12} />{host}</span>{/if}
      <button class="icon-btn" title={t("Cerrar")} onclick={onClose}><Icon name="close" size={14} /></button>
    </header>

    <form class="path" onsubmit={(e) => { e.preventDefault(); go(resolveDir(typed, { home, base: root })); }}>
      <button type="button" class="icon-btn" title={t("Carpeta superior (Retroceso)")} disabled={root === "/"} onclick={() => go(parentOf(root))}><Icon name="up" size={14} /></button>
      <button type="button" class="icon-btn" title={t("Carpeta personal")} onclick={() => go(home || "/")}><Icon name="home" size={14} /></button>
      <input bind:value={typed} spellcheck="false" aria-label={t("Ruta")} placeholder={t("~/proyectos")} />
      <button type="submit" class="ghost">{t("Ir")}</button>
    </form>

    <div class="tree">
      <FolderTree bind:this={tree} {root} {host} {showHidden} {iconsReady} bind:selected onEnter={go} onError={(e) => (error = e)} />
    </div>
    {#if error}<p class="error">{error}</p>{/if}

    <footer>
      <label class="hidden"><input type="checkbox" bind:checked={showHidden} />{t("Ocultas")}</label>
      <span class="target" title={target}>{tildify(target, home)}</span>
      <button class="ghost" onclick={onClose}>{t("Cancelar")} <kbd>Esc</kbd></button>
      <button class="primary" disabled={Boolean(error) && !selected} onclick={pick} title="Ctrl+Enter">
        {action} «{spaceNameFor(target)}»
      </button>
    </footer>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 70; background: rgb(0 0 0 / 0.45); }
  .dialog { position: absolute; left: 50%; top: 12%; transform: translateX(-50%); width: min(560px, calc(100% - 32px)); height: min(560px, calc(var(--app-h, 100vh) * 0.76)); display: flex; flex-direction: column; gap: 10px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); padding: 14px 16px; box-shadow: var(--shadow-pop); outline: none; }
  header { display: flex; align-items: center; gap: 8px; }
  .title { flex: 1; min-width: 0; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .host { display: inline-flex; align-items: center; gap: 4px; padding: 2px 8px; border-radius: var(--radius-chip); background: var(--bg-hover); color: var(--accent); font-family: var(--font-mono); font-size: 11px; }
  .icon-btn { display: grid; place-items: center; width: 26px; height: 26px; flex-shrink: 0; padding: 0; background: none; border: 0; border-radius: var(--radius-ctl); color: var(--fg-muted); cursor: pointer; }
  .icon-btn:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  .icon-btn:disabled { opacity: 0.4; cursor: default; }
  .path { display: flex; align-items: center; gap: 4px; }
  .path input { flex: 1; min-width: 0; height: 28px; background: var(--bg-input, var(--bg-panel)); border: 1px solid var(--border); border-radius: var(--radius-ctl); padding: 0 8px; color: var(--fg); font-family: var(--font-mono); font-size: 12px; outline: none; }
  .path input:focus { border-color: var(--accent); }
  .tree { flex: 1; min-height: 0; display: flex; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: var(--bg-panel); padding: 4px 0; }
  .error { margin: 0; color: var(--danger); font-size: 12px; word-break: break-word; }
  footer { display: flex; align-items: center; gap: 8px; }
  .hidden { display: inline-flex; align-items: center; gap: 4px; color: var(--fg-muted); font-size: 12px; cursor: pointer; flex-shrink: 0; }
  .target { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--fg-muted); font-family: var(--font-mono); font-size: 11px; direction: rtl; text-align: left; }
  button.ghost, button.primary { height: 28px; padding: 0 12px; border-radius: var(--radius-ctl); font: inherit; font-size: 12px; cursor: pointer; flex-shrink: 0; }
  .ghost { background: transparent; border: 1px solid var(--border); color: var(--fg-muted); }
  .ghost:hover { background: var(--bg-hover); color: var(--fg); }
  .primary { background: var(--accent); border: 1px solid transparent; color: var(--accent-fg); font-weight: 600; max-width: 220px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .primary:disabled { opacity: 0.5; cursor: default; }
  kbd { font-family: var(--font-mono); font-size: 11px; opacity: 0.7; }
</style>
