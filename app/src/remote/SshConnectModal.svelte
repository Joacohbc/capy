<script>
  import { onDestroy, onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import Icon from "@/lib/Icon.svelte";
  import { cleanSshHost, remoteStageLabel } from "@/remote/remote.js";
  import { t } from "@/lib/i18n.js";

  let { recents = [], onConnected = () => {}, onClose = () => {} } = $props();

  let configHosts = $state([]);
  let hostInput = $state("");
  let phase = $state("pick"); // pick | connecting | mismatch | browse
  let stage = $state("probing");
  let error = $state("");
  let connected = $state(null); // { host, home, arch, installed }
  let mismatch = $state(null); // { host, remoteVersion }
  let browseDir = $state("/");
  let browseEntries = $state([]);
  let browseLoading = $state(false);
  let inputEl = $state();

  const stopProgress = listen("ssh-progress", (ev) => {
    if (ev.payload?.stage) stage = ev.payload.stage;
  });

  onMount(async () => {
    configHosts = await invoke("ssh_config_hosts").catch(() => []);
    inputEl?.focus();
  });

  onDestroy(() => {
    stopProgress.then((un) => un());
  });

  async function connectTo(rawHost, forceRestart = false) {
    const clean = cleanSshHost(rawHost);
    if (!clean) {
      error = t("Destino SSH inválido (usa alias o usuario@host[:puerto]).");
      return;
    }
    hostInput = clean;
    error = "";
    stage = "probing";
    phase = "connecting";
    try {
      const res = await invoke("ssh_connect", { host: clean, forceRestartDaemon: forceRestart });
      if (res.protocol_mismatch != null) {
        mismatch = { host: res.host, remoteVersion: res.protocol_mismatch };
        phase = "mismatch";
        return;
      }
      connected = res;
      phase = "browse";
      await loadDir(res.home || "/");
    } catch (e) {
      error = String(e);
      phase = "pick";
    }
  }

  async function loadDir(dir) {
    browseDir = dir;
    browseLoading = true;
    error = "";
    try {
      const listing = await invoke("fs_list", { path: dir, host: connected.host });
      browseEntries = listing.entries.filter((e) => e.is_dir);
    } catch (e) {
      error = String(e);
      browseEntries = [];
    }
    browseLoading = false;
  }

  function parentDir(dir) {
    if (!dir || dir === "/") return "/";
    const idx = dir.replace(/\/+$/, "").lastIndexOf("/");
    return idx <= 0 ? "/" : dir.slice(0, idx);
  }

  function finish() {
    const cleanDir = browseDir.trim() || connected.home || "/";
    const folder = cleanDir === "/" ? connected.host : cleanDir.replace(/\/+$/, "").split("/").pop();
    onConnected({ host: connected.host, cwd: cleanDir, name: `${folder} (${connected.host})` });
  }

  function onKeyDown(e) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    }
  }
</script>

<div class="backdrop" role="dialog" aria-modal="true" onkeydown={onKeyDown}>
  <div class="card">
    <header>
      <h3>{t("Conectar espacio por SSH")}</h3>
      <button class="icon-btn" title={t("Cerrar")} onclick={onClose}><Icon name="close" size={14} /></button>
    </header>

    {#if phase === "pick"}
      <form class="row" onsubmit={(e) => { e.preventDefault(); connectTo(hostInput); }}>
        <input
          bind:this={inputEl}
          bind:value={hostInput}
          placeholder={t("alias o usuario@host[:puerto]")}
          spellcheck="false"
        />
        <button class="primary" type="submit">{t("Conectar")}</button>
      </form>
      {#if error}<p class="error">{error}</p>{/if}

      {#if recents.length}
        <div class="section">
          <div class="label">{t("Recientes")}</div>
          <div class="list">
            {#each recents as r (r.host)}
              <button class="item" onclick={() => connectTo(r.host)}>
                <span class="main">{r.host}</span>
                <span class="sub">{r.cwd}</span>
              </button>
            {/each}
          </div>
        </div>
      {/if}

      {#if configHosts.length}
        <div class="section">
          <div class="label">~/.ssh/config</div>
          <div class="list">
            {#each configHosts as h (h.alias)}
              <button class="item" onclick={() => connectTo(h.alias)}>
                <span class="main">{h.alias}</span>
                <span class="sub">{[h.user, h.hostname].filter(Boolean).join("@")}{h.port ? `:${h.port}` : ""}</span>
              </button>
            {/each}
          </div>
        </div>
      {/if}
    {:else if phase === "connecting"}
      <p class="status">{remoteStageLabel(stage)}</p>
      <p class="sub">{hostInput}</p>
    {:else if phase === "mismatch"}
      <p class="warn">
        {t("En {host} hay un capyd en marcha con protocolo v{remote}. Actualizarlo cerrará sus terminales activas (guardando las sesiones recuperables).", {
          host: mismatch.host,
          remote: mismatch.remoteVersion,
        })}
      </p>
      <div class="actions">
        <button class="ghost" onclick={() => { phase = "pick"; }}>{t("Cancelar")}</button>
        <button class="danger" onclick={() => connectTo(mismatch.host, true)}>{t("Actualizar y reiniciar capyd")}</button>
      </div>
    {:else if phase === "browse"}
      <div class="browse-head">
        <span class="badge">{connected.host}</span>
        <form class="row grow" onsubmit={(e) => { e.preventDefault(); loadDir(browseDir); }}>
          <input bind:value={browseDir} spellcheck="false" />
          <button class="ghost" type="button" onclick={() => loadDir(parentDir(browseDir))}>..</button>
        </form>
      </div>
      {#if error}<p class="error">{error}</p>{/if}
      <div class="list dirs">
        {#if browseLoading}
          <p class="sub">{t("Cargando carpetas…")}</p>
        {:else}
          {#each browseEntries as entry (entry.path)}
            <button class="item" onclick={() => loadDir(entry.path)}>
              <span class="main">{entry.name}/</span>
            </button>
          {:else}
            <p class="sub">{t("Sin subcarpetas")}</p>
          {/each}
        {/if}
      </div>
      <div class="actions">
        <button class="ghost" onclick={onClose}>{t("Cancelar")}</button>
        <button class="primary" onclick={finish}>{t("Abrir espacio remoto")}</button>
      </div>
    {/if}
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.55); display: flex; align-items: center; justify-content: center; z-index: 1100; }
  .card { width: min(520px, 92vw); max-height: 80vh; background: var(--bg-panel); border: 1px solid var(--border); border-radius: var(--radius-lg, 12px); padding: 16px; box-shadow: var(--shadow-lg); display: flex; flex-direction: column; gap: 12px; }
  header { display: flex; align-items: center; justify-content: space-between; }
  h3 { margin: 0; font-size: 14px; font-weight: 600; color: var(--fg); }
  .icon-btn { background: none; border: 0; color: var(--fg-muted); cursor: pointer; padding: 4px; border-radius: 6px; }
  .icon-btn:hover { background: var(--bg-hover); color: var(--fg); }
  .row { display: flex; gap: 8px; }
  .grow { flex: 1; }
  input { flex: 1; background: var(--bg-input, var(--bg)); border: 1px solid var(--border); border-radius: var(--radius-sm, 6px); padding: 7px 10px; color: var(--fg); font-family: var(--font-mono); font-size: 12.5px; }
  input:focus { outline: none; border-color: var(--accent); }
  .section { display: flex; flex-direction: column; gap: 6px; }
  .label { font-size: 11px; font-weight: 600; color: var(--fg-muted); text-transform: uppercase; letter-spacing: 0.04em; }
  .list { display: flex; flex-direction: column; gap: 2px; max-height: 200px; overflow-y: auto; }
  .dirs { max-height: 260px; border: 1px solid var(--border); border-radius: var(--radius-sm, 6px); padding: 4px; }
  .item { display: flex; justify-content: space-between; align-items: center; gap: 8px; padding: 6px 8px; border: 0; border-radius: 6px; background: transparent; color: var(--fg); cursor: pointer; text-align: left; }
  .item:hover { background: var(--bg-hover); }
  .main { font-family: var(--font-mono); font-size: 12.5px; }
  .sub { font-family: var(--font-mono); font-size: 11px; color: var(--fg-muted); margin: 0; }
  .status { margin: 8px 0 0; font-size: 13px; color: var(--fg); }
  .error { margin: 0; font-size: 12px; color: var(--danger, #e5534b); }
  .warn { margin: 0; font-size: 12.5px; color: var(--warning); line-height: 1.4; }
  .browse-head { display: flex; align-items: center; gap: 8px; }
  .badge { font-family: var(--font-mono); font-size: 11px; padding: 3px 7px; border-radius: 999px; background: var(--bg-hover); color: var(--accent); border: 1px solid var(--border); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; }
  button { padding: 6px 12px; border-radius: var(--radius-sm, 6px); font-size: 12px; cursor: pointer; border: 1px solid var(--border); }
  .ghost { background: transparent; color: var(--fg-muted); }
  .ghost:hover { background: var(--bg-hover); color: var(--fg); }
  .primary { background: var(--accent); color: var(--bg); border-color: var(--accent); font-weight: 600; }
  .danger { background: var(--danger, #e5534b); color: #fff; border-color: var(--danger, #e5534b); font-weight: 600; }
</style>
