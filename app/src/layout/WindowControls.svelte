<script>
  // Own minimize/maximize/close: the window runs undecorated so the header can host the tabs (SPEC §2.12).
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import Icon from "../lib/Icon.svelte";

  const win = getCurrentWindow();
  let maximized = $state(false);

  onMount(() => {
    const sync = () => win.isMaximized().then((m) => (maximized = m)).catch(() => {});
    sync();
    const pending = win.onResized(sync);
    return () => pending.then((off) => off());
  });
</script>

<div class="controls">
  <button title="Minimizar" aria-label="Minimizar" onclick={() => win.minimize()}><Icon name="winMinimize" size={14} /></button>
  <button title={maximized ? "Restaurar" : "Maximizar"} aria-label={maximized ? "Restaurar" : "Maximizar"} onclick={() => win.toggleMaximize()}><Icon name={maximized ? "winRestore" : "winMaximize"} size={13} /></button>
  <button class="close" title="Cerrar" aria-label="Cerrar" onclick={() => win.close()}><Icon name="close" size={14} /></button>
</div>

<style>
  .controls { display: flex; align-items: center; gap: 2px; padding: 0 6px 0 4px; }
  button { display: grid; place-items: center; width: 28px; height: 26px; border: 0; border-radius: var(--radius-ctl); background: none; color: var(--fg-muted); cursor: pointer; padding: 0; transition: background var(--ease), color var(--ease); }
  button:hover { background: var(--bg-hover); color: var(--fg); }
  .close:hover { background: color-mix(in srgb, var(--danger) 85%, transparent); color: #fff; }
</style>
