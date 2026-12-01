<script>
  import logo from "../../../assets/capy.svg?url";

  let { spaces, activeSpace, tabs, activeTab, labelFor, agentOf = () => null, onSelectSpace, onSelectTab, onCloseTab, onNewTab, gitCount = 0, gitBranch = null, gitOpen = false, onToggleGit = () => {} } = $props();
</script>

<header class="bar">
  <img class="logo" src={logo} alt="capy" width="18" height="18" />
  {#if spaces.length > 1}
    <nav class="spaces">
      {#each spaces as s (s.id)}
        <button class="space" class:active={s.id === activeSpace} onclick={() => onSelectSpace(s.id)}>{s.name}</button>
      {/each}
    </nav>
  {/if}
  <nav class="tabs">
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
        {#if agentOf(t)}<span class="agent {agentOf(t)}" title="Agente {agentOf(t)}"></span>{/if}
        <span class="label">{labelFor(t)}</span>
        <button class="close" aria-label="Cerrar pestaña" onmousedown={(e) => e.stopPropagation()} onclick={() => onCloseTab(t.id)}>×</button>
      </div>
    {/each}
    <button class="new" aria-label="Nueva pestaña" onclick={onNewTab}>+</button>
  </nav>
  <span class="fill"></span>
  {#if gitBranch !== null || gitCount}
    <button class="git" class:on={gitOpen} title="Cambios de git (Ctrl+Shift+G)" onclick={onToggleGit}>
      <span>⎇ {gitBranch ?? "HEAD"}</span>
      {#if gitCount}<span class="badge">{gitCount > 999 ? "999+" : gitCount}</span>{/if}
    </button>
  {/if}
</header>

<style>
  .bar { display: flex; align-items: stretch; height: 34px; background: var(--bg-panel); border-bottom: 1px solid var(--border); flex-shrink: 0; }
  .logo { align-self: center; margin: 0 8px 0 10px; }
  .spaces { display: flex; align-items: center; gap: 2px; padding-right: 8px; margin-right: 4px; border-right: 1px solid var(--border); }
  .space { background: none; border: 0; padding: 2px 8px; border-radius: 4px; color: var(--fg-muted); cursor: pointer; }
  .space.active { background: var(--bg-active); color: var(--fg); }
  .tabs { display: flex; align-items: stretch; min-width: 0; overflow: hidden; }
  .tab { display: flex; align-items: center; gap: 6px; padding: 0 6px 0 10px; max-width: 220px; min-width: 0; border-right: 1px solid var(--border); color: var(--fg-muted); cursor: default; }
  .tab.active { background: var(--bg); color: var(--fg); box-shadow: inset 0 2px 0 var(--accent); }
  .index { font-size: 10px; color: var(--fg-muted); }
  .agent { width: 7px; height: 7px; border-radius: 50%; flex-shrink: 0; background: var(--accent); }
  .agent.waiting { background: var(--warning); }
  .agent.done { background: var(--success, #73c991); }
  .label { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .close { background: none; border: 0; width: 18px; height: 18px; border-radius: 3px; padding: 0; color: var(--fg-muted); cursor: pointer; visibility: hidden; }
  .tab:hover .close, .tab.active .close { visibility: visible; }
  .close:hover { background: var(--bg-hover); color: var(--fg); }
  .new { background: none; border: 0; width: 30px; font-size: 16px; color: var(--fg-muted); cursor: pointer; }
  .new:hover { color: var(--fg); }
  .fill { flex: 1; }
  .git { display: flex; align-items: center; gap: 6px; background: none; border: 0; padding: 0 10px; color: var(--fg-muted); cursor: pointer; font: inherit; font-size: 12px; white-space: nowrap; }
  .git:hover, .git.on { color: var(--fg); background: var(--bg-hover); }
  .badge { min-width: 16px; padding: 0 5px; border-radius: 8px; background: var(--accent); color: var(--accent-fg); font-size: 10px; line-height: 16px; text-align: center; }
</style>
