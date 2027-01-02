<script>
  // The skills and subagents that the agents read in this Space and in the home folder, to open them like files.
  import { onDestroy, onMount, untrack } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import Icon from "@/lib/Icon.svelte";
  import { onSshConnected } from "@/remote/status.js";
  import { groupFiles, readersOf, agentsOf } from "@/skills/skills.js";
  import { DEFAULT_AGENTS, agentIconUrl } from "@/agents/agents.js";
  import { t } from "@/lib/i18n.js";

  let { root, remoteHost = null, onOpen } = $props();

  let input;
  let listEl;
  let query = $state("");
  let files = $state.raw([]);
  let loaded = $state(false);
  let loading = $state(false);
  let error = $state("");
  let collapsed = $state.raw(new Set(["bundled"]));
  let agentFilter = $state(null);
  /** The groups folded since an agent was chosen: what it reads must be seen at first. */
  let collapsedOfAgent = $state.raw(new Set());
  let requestId = 0;
  let alive = true;

  const isFiltering = $derived(query.trim().length > 0);
  const groups = $derived(groupFiles(files, query, agentFilter));
  const filterAgents = $derived(agentsOf(files));

  const folded = $derived(agentFilter ? collapsedOfAgent : collapsed);
  const isOpen = (id) => isFiltering || !folded.has(id);

  function groupTitle(id) {
    if (id === "space-skill") return t("Skills de esta carpeta");
    if (id === "space-agent") return t("Agentes de esta carpeta");
    if (id === "user-skill") return t("Tus skills");
    if (id === "user-agent") return t("Tus agentes");
    return t("Incluidas con los agentes");
  }

  async function load(loadRoot, loadHost) {
    const id = ++requestId;
    loading = true;
    error = "";
    try {
      const list = await invoke("agent_files", { root: loadRoot, host: loadHost });
      if (id !== requestId || !alive) return;
      files = list;
      const agents = agentsOf(list);
      // Without its button, nothing could remove it.
      if (agents.length < 2 || !agents.includes(agentFilter)) agentFilter = null;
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
    const next = folded.has(id) ? new Set([...folded].filter((one) => one !== id)) : new Set([...folded, id]);
    if (agentFilter) collapsedOfAgent = next;
    else collapsed = next;
  }

  function toggleAgent(agent) {
    agentFilter = agentFilter === agent ? null : agent;
    collapsedOfAgent = new Set();
  }

  function agentLabel(agent) {
    return DEFAULT_AGENTS.find((one) => one.name === agent)?.label ?? agent;
  }

  function readerTitle(reader) {
    return `${agentLabel(reader.agent)}: ${reader.folders.join(", ")}`;
  }

  /** What the icons tell, for a screen reader. */
  function rowAria(file, fileReaders) {
    const kind = file.kind === "skill" ? t("Skill") : t("Subagente");
    return [kind, file.name, file.description, fileReaders.map((reader) => agentLabel(reader.agent)).join(", ")].filter(Boolean).join(". ");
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
    {#if filterAgents.length > 1}
      <div class="agent-filters">
        {#each filterAgents as agent (agent)}
          {@const agentName = agentLabel(agent)}
          <button
            class="agent-filter"
            data-agent-filter={agent}
            aria-pressed={agentFilter === agent}
            title={t("Solo lo que lee {agent}", { agent: agentName })}
            aria-label={t("Solo lo que lee {agent}", { agent: agentName })}
            onclick={() => toggleAgent(agent)}
          >
            <img src={agentIconUrl(DEFAULT_AGENTS, agent)} alt="" />
          </button>
        {/each}
      </div>
    {/if}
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
      <div class="state">{t("No hay skills ni agentes en esta carpeta ni en tu carpeta personal")}</div>
    {:else if !groups.length}
      <div class="state">{t("Sin resultados")}</div>
    {:else}
      <div class="groups">
        {#each groups as group (group.id)}
          <div class="group">
            <button class="group-head" aria-expanded={isOpen(group.id)} onclick={() => toggle(group.id)}>
              <span class="chevron"><Icon name={isOpen(group.id) ? "chevronDown" : "chevronRight"} size={12} /></span>
              <span class="group-title">{groupTitle(group.id)}</span>
              <span class="count">{group.files.length}</span>
            </button>
            {#if isOpen(group.id)}
              <div class="rows">
                {#each group.files as file (file.path)}
                  {@const fileReaders = readersOf(file)}
                  <button
                    class="row"
                    data-path={file.path}
                    title={rowTitle(file)}
                    aria-label={rowAria(file, fileReaders)}
                    onclick={() => onOpen(file.path)}
                    onkeydown={(e) => onRowKey(e, file.path)}
                  >
                    <span class="file-icon"><Icon name={file.kind === "skill" ? "skills" : "agents"} size={14} /></span>
                    <span class="text">
                      <span class="name">{file.name}</span>
                      {#if file.description}<span class="desc">{file.description}</span>{/if}
                    </span>
                    {#if fileReaders.length}
                      <span class="readers">
                        {#each fileReaders as reader (reader.agent)}
                          {@const label = agentLabel(reader.agent)}
                          <img
                            class="reader"
                            src={agentIconUrl(DEFAULT_AGENTS, reader.agent)}
                            alt={label}
                            title={readerTitle(reader)}
                            data-agent={reader.agent}
                          />
                        {/each}
                      </span>
                    {/if}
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
  .agent-filters { display: flex; align-items: center; gap: 4px; flex-wrap: wrap; }
  .agent-filter { display: grid; place-items: center; width: 24px; height: 24px; padding: 0; background: none; border: 1px solid transparent; border-radius: var(--radius-chip); cursor: pointer; }
  .agent-filter:hover { background: var(--bg-hover); }
  .agent-filter[aria-pressed="true"] { background: var(--bg-selected); border-color: var(--line); }
  :global(html.web-touch) .agent-filter { width: 40px; height: 40px; }
  .agent-filter img { width: 14px; height: 14px; display: block; }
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
  .readers { display: flex; align-items: center; gap: 4px; flex: none; }
  .reader { width: 14px; height: 14px; display: block; }
</style>
