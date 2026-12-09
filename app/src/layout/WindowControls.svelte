<script>
  // Own minimize/maximize/close: the window runs undecorated so the header can host the tabs (.docs/design.md).
  import { onMount } from "svelte";
  import { isWebMode } from "@/lib/ipc.js";
  import { getCurrentWindow } from "@/lib/window.js";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";

  const web = isWebMode();
  const win = getCurrentWindow();
  let maximized = $state(false);

  onMount(() => {
    if (web) return;
    const sync = () => win.isMaximized().then((m) => (maximized = m)).catch(() => {});
    sync();
    const pending = win.onResized(sync);
    return () => pending.then((off) => off());
  });
</script>

{#if !web}
<div class="controls">
  <button title={t("Minimizar")} aria-label={t("Minimizar")} onclick={() => win.minimize()}><Icon name="winMinimize" size={14} /></button>
  <button title={maximized ? t("Restaurar") : t("Maximizar")} aria-label={maximized ? t("Restaurar") : t("Maximizar")} onclick={() => win.toggleMaximize()}><Icon name={maximized ? "winRestore" : "winMaximize"} size={13} /></button>
  <button class="close" title={t("Cerrar")} aria-label={t("Cerrar")} onclick={() => win.close()}><Icon name="close" size={14} /></button>
</div>
{/if}

<style>
  .controls { display: flex; align-items: center; gap: 2px; padding: 0 6px 0 4px; }
  button { display: grid; place-items: center; width: 28px; height: 26px; border: 0; border-radius: var(--radius-ctl); background: none; color: var(--fg-muted); cursor: pointer; padding: 0; transition: background var(--ease), color var(--ease); }
  button:hover { background: var(--bg-hover); color: var(--fg); }
  .close:hover { background: color-mix(in srgb, var(--danger) 85%, transparent); color: #fff; }
</style>
