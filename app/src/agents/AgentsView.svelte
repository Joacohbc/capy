<script>
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { stateLabel } from "@/agents/states.js";

  let { entries, iconFor = () => null, onSelect, hasBoards = () => false, onBoards = null, rail = false } = $props();

  const SUBAGENT_LABELS = { working: stateLabel("working"), asking: stateLabel("waiting"), done: stateLabel("done"), failed: t("falló") };
  const ORDER = { waiting: 0, working: 1, done: 2, idle: 3 };
  const sorted = $derived([...entries].sort((a, b) => ORDER[a.state] - ORDER[b.state] || a.label.localeCompare(b.label)));
</script>

{#if rail}
  <div class="rail" title={t("Agentes: {n}", { n: entries.length })}>
    <span class="rail-head"><Icon name="agents" size={16} /><span>{entries.length}</span></span>
    {#each sorted.slice(0, 8) as e (e.key ?? e.sessionId)}
      <button class="icon" title="{e.agent} · {stateLabel(e.state)}\n{e.space} › {e.label}" onclick={(ev) => { ev.stopPropagation(); onSelect(e); }}>
        {#if iconFor(e.agent)}<img src={iconFor(e.agent)} alt="" width="18" height="18" />{/if}
        <span class="dot {e.state}"></span>
      </button>
    {/each}
  </div>
{:else}
<div class="agents">
  {#each sorted as e (e.key ?? e.sessionId)}
    <div class="row">
    <button class="agent" title={e.cwd} onclick={() => onSelect(e)}>
      <span class="icon">
        {#if iconFor(e.agent)}<img src={iconFor(e.agent)} alt="" width="18" height="18" />{/if}
        <span class="dot {e.state}"></span>
      </span>
      <span class="text">
        <span class="name">{e.agent} <span class="state {e.state}">{stateLabel(e.state)}</span></span>
        <span class="meta">{e.space} › {e.label}</span>
        {#if e.report?.text}<span class="task" title={e.report.text}>{e.report.text}</span>{/if}
        {#each e.report?.subagents ?? [] as s (s.name)}
          <span class="meta sub" title={s.text ? `${s.name} · ${s.text}` : s.name}><span class="mark {s.state}"></span>{s.name} · {s.text || SUBAGENT_LABELS[s.state]}<span class="hidden">{SUBAGENT_LABELS[s.state]}</span></span>
        {/each}
        {#each e.progress ?? [] as one (`${one.space}-${one.name}-${one.task}`)}
          <span class="progress" role="progressbar" aria-label={one.task} aria-valuenow={one.percent} aria-valuemin="0" aria-valuemax="100"><span style="width:{one.percent}%"></span></span>
          <span class="meta">{[one.name, one.task, `${one.percent} %`, one.text].filter(Boolean).join(" · ")}</span>
        {/each}
      </span>
    </button>
      {#if !e.host && hasBoards(e)}
        <button class="boards" title={t("Ver sus tableros")} aria-label={t("Ver sus tableros")} onclick={() => onBoards(e)}><Icon name="board" size={14} /></button>
      {/if}
    </div>
  {:else}
    <p class="empty">{#each t("Ningún agente detectado. Inicia {examples} en una terminal; agrega otros en {file}.").split(/(\{\w+\})/) as part}{#if part === "{examples}"}<code>claude</code>, <code>codex</code>, <code>opencode</code>…{:else if part === "{file}"}<code>agents.json</code>{:else}{part}{/if}{/each}</p>
  {/each}
</div>
{/if}

<style>
  .rail { display: flex; flex-direction: column; align-items: center; gap: 6px; }
  .rail .icon { background: none; border: 0; padding: 0; cursor: pointer; }
  .rail-head { display: flex; flex-direction: column; align-items: center; gap: 2px; color: var(--fg-muted); font-family: var(--font-mono); font-size: 9.5px; font-weight: 600; }
  .agents { flex: 1; min-height: 0; overflow-y: auto; }
  .row { display: flex; }
  .agent { flex: 1; min-width: 0; display: flex; align-items: center; gap: 8px; padding: 4px 10px; border: 0; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .agent:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
  .row:hover { background: var(--bg-hover); }
  .icon { position: relative; width: 18px; height: 18px; flex-shrink: 0; }
  .icon img { display: block; }
  .dot { position: absolute; right: -3px; bottom: -3px; width: 8px; height: 8px; border-radius: 50%; background: var(--fg-muted); box-shadow: 0 0 0 2px var(--bg-panel); }
  .dot.working { background: var(--accent); animation: pulse 1.2s ease-in-out infinite; }
  .dot.waiting { background: var(--warning); }
  .dot.done { background: var(--success, #73c991); }
  @keyframes pulse { 50% { opacity: 0.35; } }
  .text { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .name { font-weight: 600; }
  .state { font-weight: normal; font-size: 11px; color: var(--fg-muted); }
  .state.waiting { color: var(--warning); }
  .meta { font-size: 11px; color: var(--fg-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .task { font-size: 11.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sub { padding-left: 2px; }
  .mark { display: inline-block; width: 6px; height: 6px; margin-right: 6px; border-radius: 50%; background: var(--accent); }
  .mark.asking { background: var(--warning); }
  .mark.done { background: var(--success); }
  .mark.failed { background: var(--danger); }
  .hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .progress { height: 3px; margin: 3px 0; border-radius: 2px; background: var(--line); overflow: hidden; }
  .progress span { display: block; height: 100%; background: var(--accent); }
  .empty { color: var(--fg-muted); padding: 8px 12px; margin: 0; font-size: 12px; }
  .boards { border: 0; padding: 0; display: grid; place-items: center; flex-shrink: 0; width: 32px; border-radius: var(--radius-chip); background: none; color: var(--fg-faint); cursor: pointer; transition: background var(--ease), color var(--ease); }
  :global(html.web-touch) .boards { width: 44px; min-height: 40px; }
  .boards:hover { background: var(--bg-hover); color: var(--fg); }
  .boards:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
  code { font-family: var(--font-mono); }
</style>
