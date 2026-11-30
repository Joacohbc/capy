<script>
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import logo from "../../assets/capy.svg?url";
  import TerminalPanel from "./terminal/TerminalPanel.svelte";
  import { mark } from "./lib/bench.js";

  let session = $state(null);
  let home = $state(null);
  let title = $state("");
  let generation = $state(0);

  function persist() {
    invoke("state_save", { name: "session", json: JSON.stringify(session) });
  }

  onMount(async () => {
    const [info, saved] = await Promise.all([invoke("app_info"), invoke("state_load", { name: "session" })]);
    home = info.home;
    session = saved ? JSON.parse(saved) : {};
    mark("ready");
  });
</script>

<div class="window">
  <header class="titlebar">
    <img src={logo} alt="" width="18" height="18" />
    <span class="name">capy</span>
    {#if title}<span class="title">{title}</span>{/if}
  </header>
  <main>
    {#if session}
      {#key generation}
        <TerminalPanel
          sessionId={session.terminal?.id ?? null}
          cwd={session.terminal?.cwd ?? home}
          onSession={(info) => { session.terminal = { id: info.id, cwd: info.cwd }; persist(); }}
          onTitle={(t) => (title = t ?? "")}
          onClosed={() => { session.terminal = null; persist(); generation++; }}
        />
      {/key}
    {/if}
  </main>
</div>

<style>
  .window { display: flex; flex-direction: column; height: 100%; }
  .titlebar { display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 10px; background: var(--bg-panel); border-bottom: 1px solid var(--border); flex-shrink: 0; }
  .name { font-weight: 600; }
  .title { color: var(--fg-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  main { flex: 1; min-height: 0; }
</style>
