<script>
  // The skills and subagents that the agents read in this Space and in the home folder, to open them like files.
  import { onDestroy, onMount, untrack } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import Icon from "@/lib/Icon.svelte";
  import { onSshConnected } from "@/remote/status.js";
  import { groupFiles } from "@/skills/skills.js";
  import { t } from "@/lib/i18n.js";

  let { root, remoteHost = null, onOpen } = $props();

  let input;
  let listEl;
  let query = $state("");
  let files = $state.raw([]);
  let loaded = $state(false);
  let loading = $state(false);
  let error = $state("");
  let collapsed = $state.raw(new Set());
  let requestId = 0;
  let alive = true;

  const isFiltering = $derived(query.trim().length > 0);
  const groups = $derived(groupFiles(files, query));

  function groupTitle(id) {
    if (id === "space-skill") return t("Skills del espacio");
    if (id === "space-agent") return t("Agentes del espacio");
    if (id === "user-skill") return t("Tus skills");
    return t("Tus agentes");
  }

  async function load(loadRoot, loadHost) {
    const id = ++requestId;
    loading = true;
    error = "";
    try {
      const list = await invoke("agent_files", { root: loadRoot, host: loadHost });
      if (id !== requestId || !alive) return;
      files = list;
      loaded = true;
      loading = false;
    } catch (e) {
      if (id !== requestId || !alive) return;
      loading = false;
      if (!files.length) error = typeof e === "string" ? e : (e?.message ?? String(e));
    }
  }

  // Derived: the Space is a new object with every change of its tabs.
  const folder = $derived(root);
  const host = $derived(remoteHost);
  $effect(() => {
    const [loadRoot, loadHost] = [folder, host];
    untrack(() => {
      // The list of another Space must not stay to be clicked.
      files = [];
      loaded = false;
      load(loadRoot, loadHost);
    });
  });
  // A Space restored before its host finished connecting.
  $effect(() => onSshConnected(host, () => untrack(() => load(folder, host))));

  const onWindowFocus = () => load(root, remoteHost);

  export function focus() {
    input?.focus();
    input?.select();
  }

  onMount(() => {
    window.addEventListener("focus", onWindowFocus);
  });

  onDestroy(() => {
    alive = false;
    window.removeEventListener("focus", onWindowFocus);
  });

  function toggle(id) {
    collapsed = collapsed.has(id)
      ? new Set([...collapsed].filter((one) => one !== id))
      : new Set([...collapsed, id]);
  }

  function rowButtons() {
    return [...(listEl?.querySelectorAll("button[data-path]") ?? [])];
  }

  function onInputKey(e) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      rowButtons()[0]?.focus();
    } else if (e.key === "Escape" && query) {
      e.preventDefault();
      e.stopPropagation();
      query = "";
    }
  }

  function onRowKey(e, path) {
    // Not left to the click that the button makes by itself: that one forgets Ctrl.
    if (e.key === "Enter") {
      e.preventDefault();
      onOpen(path);
      return;
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const buttons = rowButtons();
    const at = buttons.indexOf(e.currentTarget);
    if (e.key === "ArrowDown") buttons[at + 1]?.focus();
    else if (at <= 0) input?.focus();
    else buttons[at - 1]?.focus();
  }

  const rowTitle = (file) => (file.description ? `${file.description}\n${file.path}` : file.path);
</script>

<div class="skills">
  <div class="form">
    <div class="field">
      <span class="lead"><Icon name="search" size={13} /></span>
      <input
        bind:this={input}
        bind:value={query}
        onkeydown={onInputKey}
        placeholder={t("Filtrar skills y agentes")}
        aria-label={t("Filtrar skills y agentes")}
        spellcheck="false"
      />
    </div>
  </div>
  <div class="list" bind:this={listEl}>
    {#if error}
      <div class="state error-state">
        <span class="error">{error}</span>
        <button class="retry" onclick={() => load(root, remoteHost)}>{t("Reintentar")}</button>
      </div>
    {:else if !loaded && loading}
      <div class="state">{t("Cargando…")}</div>
    {:else if loaded && !files.length}
      <div class="state">{t("No hay skills ni agentes en este espacio ni en tu carpeta personal")}</div>
    {:else if !groups.length}
      <div class="state">{t("Sin resultados")}</div>
    {:else}
      <div class="groups">
        {#each groups as group (group.id)}
          <div class="group">
            <button class="group-head" aria-expanded={isFiltering || !collapsed.has(group.id)} onclick={() => toggle(group.id)}>
              <span class="chevron"><Icon name={isFiltering || !collapsed.has(group.id) ? "chevronDown" : "chevronRight"} size={12} /></span>
              <span class="group-title">{groupTitle(group.id)}</span>
              <span class="count">{group.files.length}</span>
            </button>
            {#if isFiltering || !collapsed.has(group.id)}
              <div class="rows">
                {#each group.files as file (file.path)}
                  <button
                    class="row"
                    data-path={file.path}
                    title={rowTitle(file)}
                    onclick={() => onOpen(file.path)}
                    onkeydown={(e) => onRowKey(e, file.path)}
                  >
                    <span class="file-icon"><Icon name={file.kind === "skill" ? "skills" : "agents"} size={14} /></span>
                    <span class="text">
                      <span class="name">{file.name}</span>
                      {#if file.description}<span class="desc">{file.description}</span>{/if}
                    </span>
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .skills { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .form { display: flex; flex-direction: column; gap: 6px; padding: 0 10px 8px; }
  .field { display: flex; align-items: center; height: 30px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); transition: border-color var(--ease); }
  .lead { display: grid; place-items: center; padding: 0 2px 0 8px; color: var(--fg-faint); }
  .field:focus-within { border-color: var(--accent); }
  .field input { flex: 1; min-width: 0; height: 28px; border: 0; background: none; color: var(--fg); font: inherit; padding: 0 8px; outline: none; }
  .field input::placeholder { color: var(--fg-faint); }
  .list { flex: 1; min-height: 0; overflow-y: auto; overflow-x: hidden; padding: 0 6px 8px; }
  .state { padding: 8px 4px; font-size: 11px; color: var(--fg-muted); }
  .error-state { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .error { color: var(--danger); }
  .retry { background: none; border: 1px solid var(--line); border-radius: var(--radius-chip); color: var(--accent-text, var(--accent)); cursor: pointer; font: inherit; font-size: 11px; padding: 2px 8px; }
  .group { margin-bottom: 4px; }
  .group-head { display: flex; align-items: center; gap: 6px; width: 100%; height: var(--list-row, 26px); padding: 0 8px; background: none; border: 0; border-radius: var(--radius-ctl); color: var(--fg-muted); font: inherit; font-size: 11px; font-weight: 600; text-align: left; cursor: pointer; }
  .group-head:hover { background: var(--bg-hover); color: var(--fg); }
  .chevron { width: 12px; flex: none; display: grid; place-items: center; color: var(--fg-muted); }
  .group-title { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .count { font-size: 10px; padding: 0 6px; border-radius: 8px; background: var(--bg-selected); color: var(--fg-muted); font-variant-numeric: tabular-nums; }
  .row { display: flex; align-items: center; gap: 6px; width: 100%; min-height: var(--list-row, 28px); padding: 4px 8px 4px 26px; background: none; border: 0; border-radius: var(--radius-ctl); color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .row:hover, .row:focus-visible { background: var(--bg-hover); outline: none; }
  .file-icon { display: grid; place-items: center; flex: none; color: var(--fg-muted); }
  .text { display: flex; flex-direction: column; min-width: 0; flex: 1; }
  .name { font-size: 12px; color: var(--fg); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .desc { font-size: 11px; color: var(--fg-muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
</style>
