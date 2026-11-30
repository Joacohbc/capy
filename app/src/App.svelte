<script>
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import logo from "../../assets/capy.svg?url";

  let info = $state(null);

  onMount(async () => {
    info = await invoke("app_info");
    invoke("bench_mark", { label: "ready" });
  });
</script>

<div class="window">
  <header class="titlebar">
    <img src={logo} alt="" width="18" height="18" />
    <span class="name">capy</span>
    {#if info}<span class="version">v{info.version}</span>{/if}
  </header>
  <main class="empty">
    <img src={logo} alt="capy" width="96" height="96" />
    <p>No hay paneles abiertos</p>
  </main>
</div>

<style>
  .window { display: flex; flex-direction: column; height: 100%; }
  .titlebar { display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 10px; background: var(--bg-panel); border-bottom: 1px solid var(--border); }
  .name { font-weight: 600; }
  .version { color: var(--fg-muted); }
  .empty { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; color: var(--fg-muted); }
</style>
