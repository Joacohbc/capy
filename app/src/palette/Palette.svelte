<script>
  import { onMount, tick } from "svelte";
  import { highlight, rank } from "./fuzzy.js";
  import { detectMode, orderCommands, runEntries, switchEntries } from "./sources.js";
  import { chordLabel } from "../keymap/keymap.js";
  import SpaceBadge from "../layout/SpaceBadge.svelte";

  const MAX_VISIBLE = 200;
  const MODES = { commands: "Comandos", switch: "Cambiar", run: "Ejecutar", files: "Archivos", pick: "Elegir" };

  let {
    initial = "",
    commands,
    commandMru,
    chordFor,
    ws,
    titleOf,
    aliases,
    recentRuns,
    files = null,
    picker = null,
    filesOnly = false,
    onCommand,
    onSwitch,
    onRun,
    onOpenFile = () => {},
    switchIcon = () => ({}),
    onClose,
  } = $props();

  let text = $state(initial);
  let selected = $state(0);
  let filter = $state("all");
  let fileResults = $state([]);
  let input;
  let list;
  let fileRequest = 0;

  const parsed = $derived(picker ? { mode: "pick", query: text } : filesOnly ? { mode: "files", query: text } : detectMode(text));

  const results = $derived.by(() => {
    const { mode, query } = parsed;
    if (mode === "pick") {
      // Captured now: accepting closes the palette first, which clears the `picker` prop.
      const onPick = picker.onPick;
      return rank(picker.items, query, (i) => i.label, MAX_VISIBLE).map(({ item, positions }) => ({
        key: item.key ?? item.label, label: item.label, positions, detail: item.detail, icon: item.icon ?? "•", iconUrl: item.iconUrl, badge: item.badge, active: item.active, run: () => onPick(item),
      }));
    }
    if (mode === "commands") {
      return rank(orderCommands(commands, commandMru), query, (c) => c.title, MAX_VISIBLE).map(({ item, positions }) => ({
        key: item.id, label: item.title, positions, hint: chordFor(item.id) ? chordLabel(chordFor(item.id)) : "", icon: "›", run: () => onCommand(item.id),
      }));
    }
    if (mode === "switch") {
      return rank(switchEntries(ws, titleOf, filter), query, (e) => `${e.label} ${e.detail}`, MAX_VISIBLE).map(({ item, positions }) => ({
        key: item.id, label: item.label, positions: positions.filter((p) => p < item.label.length), detail: item.detail, icon: item.kind === "space" ? "◫" : "▭", ...switchIcon(item), active: item.active, run: () => onSwitch(item),
      }));
    }
    if (mode === "run") {
      const { entries, typed } = runEntries(aliases, recentRuns, query);
      const ranked = rank(entries, query, (e) => e.key, MAX_VISIBLE).map(({ item, positions }) => ({
        key: `${item.kind}:${item.name}`, label: item.name, positions: positions.filter((p) => p < item.name.length), detail: item.kind === "alias" ? `${item.command}${item.description ? ` — ${item.description}` : ""}` : item.description, icon: item.kind === "alias" ? "λ" : "↻", run: () => onRun(item),
      }));
      return typed && !ranked.some((r) => r.label === typed.name) ? [{ key: "typed", label: typed.name, positions: [], detail: "ejecutar en una terminal nueva", icon: "▶", run: () => onRun(typed) }, ...ranked] : ranked;
    }
    return fileResults;
  });

  $effect(() => {
    const { mode, query } = parsed;
    if (mode !== "files" || !files) {
      fileResults = [];
      return;
    }
    const request = ++fileRequest;
    files(query).then((items) => {
      if (request === fileRequest) fileResults = items.map((f) => ({ ...f, run: () => onOpenFile(f) }));
    });
  });

  $effect(() => {
    void results;
    selected = 0;
  });

  async function scrollIntoView() {
    await tick();
    list?.querySelector(".item.selected")?.scrollIntoView({ block: "nearest" });
  }

  function accept(item) {
    if (!item) return;
    onClose();
    item.run();
  }

  function onKeyDown(e) {
    if (e.key === "Escape") { e.preventDefault(); onClose(); return; }
    if (e.key === "ArrowDown" || (e.ctrlKey && e.key === "n")) { e.preventDefault(); selected = Math.min(results.length - 1, selected + 1); scrollIntoView(); return; }
    if (e.key === "ArrowUp" || (e.ctrlKey && e.key === "p")) { e.preventDefault(); selected = Math.max(0, selected - 1); scrollIntoView(); return; }
    if (e.key === "PageDown") { e.preventDefault(); selected = Math.min(results.length - 1, selected + 10); scrollIntoView(); return; }
    if (e.key === "PageUp") { e.preventDefault(); selected = Math.max(0, selected - 10); scrollIntoView(); return; }
    if (e.key === "Enter") { e.preventDefault(); accept(results[selected]); return; }
    if (e.key === "Tab" && parsed.mode === "switch") { e.preventDefault(); const order = ["all", "spaces", "tabs"]; filter = order[(order.indexOf(filter) + (e.shiftKey ? 2 : 1)) % 3]; }
  }

  onMount(() => {
    input.focus();
    input.setSelectionRange(text.length, text.length);
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="backdrop" onmousedown={onClose}>
  <div class="palette" onmousedown={(e) => e.stopPropagation()}>
    <div class="head">
      <span class="mode">{MODES[parsed.mode]}</span>
      <input bind:this={input} bind:value={text} onkeydown={onKeyDown} spellcheck="false" placeholder={picker?.placeholder ?? (filesOnly ? "Buscar archivo por nombre, o pegar una ruta" : "Comando · @ cambiar · > ejecutar · / ruta")} />
    </div>
    {#if parsed.mode === "switch"}
      <div class="chips">
        {#each [["all", "All"], ["spaces", "Spaces"], ["tabs", "Tabs"]] as [value, label]}
          <button class="chip" class:on={filter === value} onclick={() => { filter = value; input.focus(); }}>{label}</button>
        {/each}
        <span class="tip"><kbd>Tab</kbd> cambia el filtro</span>
      </div>
    {/if}
    <div class="list" bind:this={list} role="listbox">
      {#each results as item, i (item.key)}
        <div class="item" class:selected={i === selected} role="option" aria-selected={i === selected} onmousemove={() => (selected = i)} onclick={() => accept(item)}>
          {#if item.badge}<SpaceBadge space={item.badge} size={18} />{:else if item.iconUrl}<img class="icon" src={item.iconUrl} alt="" width="16" height="16" />{:else}<span class="icon glyph">{item.icon}</span>{/if}
          <span class="label">{#each highlight(item.label, item.positions) as part}<span class:hit={part.hit}>{part.text}</span>{/each}</span>
          {#if item.active}<span class="badge">actual</span>{/if}
          {#if item.detail}<span class="detail">{item.detail}</span>{/if}
          {#if item.hint}<kbd class="hint">{item.hint}</kbd>{/if}
        </div>
      {:else}
        <div class="empty">{parsed.mode === "files" && !files ? "La búsqueda de archivos llega con el editor" : "Sin resultados"}</div>
      {/each}
    </div>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 50; }
  .palette { position: absolute; left: 50%; top: 48px; transform: translateX(-50%); width: min(640px, calc(100% - 32px)); background: var(--bg-elevated); border: 1px solid var(--border); border-radius: 6px; box-shadow: 0 12px 32px rgb(0 0 0 / 0.5); overflow: hidden; }
  .head { display: flex; align-items: center; gap: 8px; padding: 6px 8px; border-bottom: 1px solid var(--border); }
  .mode { font-size: 11px; padding: 1px 6px; border-radius: 3px; background: var(--bg-active); color: var(--fg-muted); white-space: nowrap; }
  input { flex: 1; min-width: 0; background: var(--bg); border: 1px solid var(--accent); border-radius: 3px; padding: 4px 8px; color: var(--fg); font: inherit; outline: none; }
  .chips { display: flex; align-items: center; gap: 4px; padding: 4px 8px; border-bottom: 1px solid var(--border); }
  .chip { background: none; border: 1px solid var(--border); border-radius: 10px; padding: 0 8px; font-size: 11px; color: var(--fg-muted); cursor: pointer; }
  .chip.on { background: var(--accent); border-color: var(--accent); color: var(--accent-fg); }
  .tip { margin-left: auto; font-size: 11px; color: var(--fg-muted); }
  .list { max-height: min(420px, 60vh); overflow-y: auto; padding: 4px 0; }
  .item { display: flex; align-items: center; gap: 8px; padding: 3px 10px; cursor: pointer; min-width: 0; }
  .item.selected { background: var(--bg-active); box-shadow: inset 2px 0 0 var(--accent); }
  .icon { width: 16px; flex-shrink: 0; text-align: center; color: var(--fg-muted); }
  .label { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; flex-shrink: 1; }
  .hit { color: var(--accent-text, #4daafc); font-weight: 600; }
  .detail { color: var(--fg-muted); font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; flex: 1; min-width: 0; }
  .badge { font-size: 10px; padding: 0 5px; border-radius: 3px; background: var(--bg-active); color: var(--fg-muted); }
  .hint { margin-left: auto; font-family: var(--font-mono); font-size: 11px; color: var(--fg-muted); white-space: nowrap; }
  kbd { font-family: var(--font-mono); font-size: 11px; }
  .empty { padding: 10px; color: var(--fg-muted); text-align: center; }
</style>
