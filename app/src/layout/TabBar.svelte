<script>
  import Icon from "../lib/Icon.svelte";
  import logo from "../../../assets/capy.svg?url";
  import WindowControls from "./WindowControls.svelte";

  let { tabs, activeTab, labelFor, iconOf = () => null, agentOf = () => null, onSelectTab, onCloseTab, onNewTab, gitCount = 0, gitBranch = null, gitOpen = false, onToggleGit = () => {}, showLogo = true, onShowNav = () => {}, editorMode = false, onToggleMode = () => {}, filesOpen = true, onToggleFiles = () => {} } = $props();
</script>

<header class="bar" data-tauri-drag-region>
  {#if showLogo}<button class="logo" title="Mostrar espacios (Ctrl+Shift+B)" onclick={onShowNav}><img src={logo} alt="capy" width="18" height="18" /></button>{/if}
  <nav class="tabs" data-tauri-drag-region>
    {#each tabs as t, i (t.id)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="tab"
        class:active={t.id === activeTab}
        role="tab"
        tabindex="-1"
        aria-selected={t.id === activeTab}
        onmousedown={(e) => { if (e.button === 1) { e.preventDefault(); onCloseTab(t.id); } else if (e.button === 0) onSelectTab(t.id); }}
      >
        {#if i < 9}<span class="index">{i + 1}</span>{/if}
        {#if agentOf(t)}
          {@const a = agentOf(t)}
          <span class="agent {a.state}" title="{a.name}: {a.state}"><img src={a.icon} alt="" width="14" height="14" /><span class="state"></span></span>
        {:else if iconOf(t)}
          <img class="kind" src={iconOf(t)} alt="" width="14" height="14" />
        {/if}
        <span class="label">{labelFor(t)}</span>
        <button class="close" aria-label="Cerrar pestaña" onmousedown={(e) => e.stopPropagation()} onclick={() => onCloseTab(t.id)}><Icon name="close" size={12} /></button>
      </div>
    {/each}
    <button class="new" aria-label="Nueva pestaña" onclick={onNewTab}><Icon name="plus" size={16} /></button>
  </nav>
  <span class="fill" data-tauri-drag-region></span>
  {#if !editorMode}
    <button class="tool" class:on={filesOpen} title="Mostrar u ocultar archivos (Ctrl+Shift+E)" onclick={onToggleFiles}>
      <Icon name="files" size={14} /> Archivos
    </button>
  {/if}
  <button class="tool" class:on={editorMode} title={editorMode ? "Modo Editor: explorador fijo (Ctrl+Shift+M para modo Normal)" : "Modo Normal: explorador ocultable (Ctrl+Shift+M para modo Editor)"} onclick={onToggleMode}>
    <Icon name="editor" size={14} /> Editor
  </button>
  {#if gitBranch !== null || gitCount}
    <button class="git" class:on={gitOpen} title="Cambios de git (Ctrl+Shift+G)" onclick={onToggleGit}>
      <Icon name="branch" size={14} /><span>{gitBranch ?? "HEAD"}</span>
      {#if gitCount}<span class="badge">{gitCount > 999 ? "999+" : gitCount}</span>{/if}
    </button>
  {/if}
  <WindowControls />
</header>

<style>
  .bar { display: flex; align-items: center; gap: 2px; height: 40px; padding: 0 0 0 var(--gap); background: var(--bg-app); flex-shrink: 0; }
  .logo { display: grid; place-items: center; background: none; border: 0; height: 28px; padding: 0 8px; border-radius: var(--radius-ctl); cursor: pointer; }
  .logo:hover { background: var(--bg-hover); }
  .tool, .git { display: flex; align-items: center; gap: 6px; height: 28px; background: none; border: 0; padding: 0 10px; border-radius: var(--radius-ctl); color: var(--fg-muted); cursor: pointer; font: inherit; font-size: 12px; white-space: nowrap; transition: background var(--ease), color var(--ease); }
  .tool:hover, .git:hover { color: var(--fg); background: var(--bg-hover); }
  .tool.on, .git.on { color: var(--fg); background: var(--bg-selected); }
  .tabs { display: flex; align-items: center; gap: 2px; min-width: 0; height: 100%; overflow: hidden; }
  .tab { display: flex; align-items: center; gap: 6px; height: 28px; padding: 0 4px 0 10px; max-width: 220px; min-width: 0; border: 1px solid transparent; border-radius: var(--radius-ctl); color: var(--fg-muted); font-size: 12px; cursor: default; transition: background var(--ease), color var(--ease); }
  .tab:hover { color: var(--fg); background: var(--bg-hover); }
  .tab.active { background: var(--bg-selected); border-color: var(--line); color: var(--fg); }
  .index { font-family: var(--font-mono); font-size: 10px; color: var(--fg-faint); }
  .agent { position: relative; display: grid; place-items: center; flex-shrink: 0; }
  .agent img { display: block; }
  .agent .state { position: absolute; right: -2px; bottom: -2px; width: 6px; height: 6px; border-radius: 50%; background: var(--accent); box-shadow: 0 0 0 1.5px var(--bg-app); }
  .agent.waiting .state { background: var(--warning); }
  .agent.done .state { background: var(--success); }
  .agent.idle .state { display: none; }
  .kind { display: block; flex-shrink: 0; }
  .label { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .close { display: grid; place-items: center; flex-shrink: 0; background: none; border: 0; width: 18px; height: 18px; border-radius: var(--radius-chip); padding: 0; color: var(--fg-muted); cursor: pointer; visibility: hidden; }
  .tab:hover .close, .tab.active .close { visibility: visible; }
  .close:hover { background: var(--bg-hover); color: var(--fg); }
  .new { display: grid; place-items: center; flex-shrink: 0; background: none; border: 0; width: 28px; height: 28px; border-radius: var(--radius-ctl); color: var(--fg-muted); cursor: pointer; }
  .new:hover { color: var(--fg); background: var(--bg-hover); }
  .fill { flex: 1; align-self: stretch; }
  .badge { min-width: 16px; padding: 0 5px; border-radius: 8px; background: var(--accent); color: var(--accent-fg); font-size: 10px; line-height: 16px; text-align: center; font-variant-numeric: tabular-nums; }
</style>
