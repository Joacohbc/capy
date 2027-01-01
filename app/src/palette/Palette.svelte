<script>
  import { onMount, tick } from "svelte";
  import { highlight, rank } from "@/palette/fuzzy.js";
  import { hasFeature } from "@/lib/platform.js";
  import { detectMode, linkEntries, linkIn, orderCommands, runEntries, switchEntries } from "@/palette/sources.js";
  import { chordLabel } from "@/keymap/keymap.js";
  import PanelIcon from "@/layout/PanelIcon.svelte";
  import SpaceBadge from "@/layout/SpaceBadge.svelte";
  import Icon from "@/lib/Icon.svelte";
  import { ICONS } from "@/icons/catalog.js";
  import { t } from "@/lib/i18n.js";

  const MAX_VISIBLE = 200;
  const MODES = { commands: t("Comandos"), switch: t("Cambiar"), run: t("Ejecutar"), files: t("Archivos"), pick: t("Elegir") };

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
    onOpenLink = null,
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

  const iconName = (icon) => typeof icon === "string" && Object.hasOwn(ICONS, icon);
  const iconText = (icon) => (typeof icon === "string" ? icon : "");

  const parsed = $derived(picker ? { mode: "pick", query: text } : filesOnly ? { mode: "files", query: text } : detectMode(text));
  const activeFilter = $derived(parsed.mode === "switch" ? (parsed.filter ?? filter) : filter);

  const results = $derived.by(() => {
    const { mode, query } = parsed;
    if (mode === "pick") {
      // Captured now: accepting closes the palette first, which clears the `picker` prop.
      const onPick = picker.onPick;
      const ranked = rank(picker.items, query, (i) => i.label, MAX_VISIBLE).map(({ item, positions }) => ({
        key: item.key ?? item.label, label: item.label, positions, detail: item.detail, icon: item.icon ?? null, iconUrl: item.iconUrl, badge: item.badge, active: item.active, run: () => onPick(item),
      }));
      // A free-text picker (e.g. a name): the typed text is always the first entry.
      const typed = picker.typed?.(query);
      return typed ? [{ key: "typed", label: typed.label, positions: [], detail: typed.detail, icon: typed.icon ?? "pencil", run: () => onPick(typed) }, ...ranked] : ranked;
    }
    if (mode === "commands") {
      const link = onOpenLink && linkIn(query);
      const ranked = rank(orderCommands(commands, commandMru), query, (c) => c.title, MAX_VISIBLE).map(({ item, positions }) => ({
        key: item.id, label: item.title, positions, hint: chordFor(item.id) ? chordLabel(chordFor(item.id)) : "", icon: "chevronRight", run: () => onCommand(item.id),
      }));
      return link ? [...linkEntries(link, hasFeature("desktopApps")).map(({ where, ...entry }) => ({ ...entry, positions: [], run: () => onOpenLink(link, where) })), ...ranked] : ranked;
    }
    if (mode === "switch") {
      return rank(switchEntries(ws, titleOf, activeFilter), query, (e) => `${e.label} ${e.detail}`, MAX_VISIBLE).map(({ item, positions }) => ({
        key: item.id, label: item.label, positions: positions.filter((p) => p < item.label.length), detail: item.detail, icon: item.kind === "space" ? "panel" : null, ...switchIcon(item), active: item.active, run: () => onSwitch(item),
      }));
    }
    if (mode === "run") {
      const { entries, typed } = runEntries(aliases, recentRuns, query);
      const ranked = rank(entries, query, (e) => e.key, MAX_VISIBLE).map(({ item, positions }) => ({
        key: `${item.kind}:${item.name}`, label: item.name, positions: positions.filter((p) => p < item.name.length), detail: item.kind === "alias" ? `${item.command}${item.description ? ` — ${item.description}` : ""}` : item.description, icon: item.kind === "alias" ? "code" : "refresh", run: () => onRun(item),
      }));
      return typed && !ranked.some((r) => r.label === typed.name) ? [{ key: "typed", label: typed.name, positions: [], detail: t("ejecutar en una terminal nueva"), icon: "play", run: () => onRun(typed) }, ...ranked] : ranked;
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

  function setSwitchFilter(next) {
    filter = next;
    if (parsed.mode === "switch" && parsed.filter) {
      const q = parsed.query;
      text = next === "all" ? `@${q}` : `@${next[0]}${q ? ` ${q}` : ""}`;
    }
  }

  function onKeyDown(e) {
    if (e.key === "Escape") { e.preventDefault(); onClose(); return; }
    if (e.key === "ArrowDown" || (e.ctrlKey && e.key === "n")) { e.preventDefault(); selected = Math.min(results.length - 1, selected + 1); scrollIntoView(); return; }
    if (e.key === "ArrowUp" || (e.ctrlKey && e.key === "p")) { e.preventDefault(); selected = Math.max(0, selected - 1); scrollIntoView(); return; }
    if (e.key === "PageDown") { e.preventDefault(); selected = Math.min(results.length - 1, selected + 10); scrollIntoView(); return; }
    if (e.key === "PageUp") { e.preventDefault(); selected = Math.max(0, selected - 10); scrollIntoView(); return; }
    if (e.key === "Enter") { e.preventDefault(); accept(results[selected]); return; }
    if (e.key === "Tab" && parsed.mode === "switch") { e.preventDefault(); const order = ["all", "spaces", "tabs"]; setSwitchFilter(order[(order.indexOf(activeFilter) + (e.shiftKey ? 2 : 1)) % 3]); }
  }

  onMount(async () => {
    input.focus();
    input.setSelectionRange(text.length, text.length);
    // The command that opened this list gives the keyboard back to the panel in the same update.
    await tick();
    input?.focus();
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="backdrop" onmousedown={onClose}>
  <div class="palette" onmousedown={(e) => e.stopPropagation()}>
    <div class="head">
      <span class="mode">{MODES[parsed.mode]}</span>
      <input bind:this={input} bind:value={text} onkeydown={onKeyDown} spellcheck="false" placeholder={picker?.placeholder ?? (filesOnly ? t("Buscar archivo por nombre, o pegar una ruta") : t("Comando · @ cambiar · > ejecutar · / ruta"))} />
      {#if picker?.action}<button class="action" class:danger={picker.action.danger} onclick={() => { const run = picker.action.run; onClose(); run(); }}>{picker.action.label}</button>{/if}
    </div>
    {#if parsed.mode === "switch"}
      <div class="chips">
        {#each [["all", t("Todo")], ["spaces", t("Espacios")], ["tabs", t("Pestañas")]] as [value, label]}
          <button class="chip" class:on={activeFilter === value} onclick={() => { setSwitchFilter(value); input.focus(); }}>{label}</button>
        {/each}
        <span class="tip"><kbd>Tab</kbd> {t("cambia el filtro")}</span>
      </div>
    {/if}
    <div class="list" bind:this={list} role="listbox">
      {#each results as item, i (item.key)}
        <div class="item" class:selected={i === selected} role="option" aria-selected={i === selected} onmousemove={() => (selected = i)} onclick={() => accept(item)}>
          {#if item.badge}<SpaceBadge space={item.badge} size={18} />{:else if item.icon && typeof item.icon === "object"}<span class="icon"><PanelIcon icon={item.icon} size={16} /></span>{:else if item.iconUrl}<img class="icon" src={item.iconUrl} alt="" width="16" height="16" />{:else}<span class="icon">{#if iconName(item.icon)}<Icon name={item.icon} size={14} />{:else}{iconText(item.icon)}{/if}</span>{/if}
          <span class="label">{#each highlight(item.label, item.positions) as part}<span class:hit={part.hit}>{part.text}</span>{/each}</span>
          {#if item.active}<span class="badge">{t("actual")}</span>{/if}
          {#if item.detail}<span class="detail">{item.detail}</span>{/if}
          {#if item.hint}<kbd class="hint">{item.hint}</kbd>{/if}
        </div>
      {:else}
        <div class="empty">{parsed.mode === "files" && !files ? t("La búsqueda de archivos llega con el editor") : t("Sin resultados")}</div>
      {/each}
    </div>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 50; }
  .palette { position: absolute; left: 50%; top: 48px; transform: translateX(-50%); width: min(640px, calc(100% - 32px)); background: var(--bg-raised); border: 1px solid var(--line); border-radius: 10px; box-shadow: var(--shadow-pop); overflow: hidden; }
  .head { display: flex; align-items: center; gap: 8px; padding: 8px 10px; border-bottom: 1px solid var(--line); }
  .mode { font-size: 11px; padding: 1px 7px; border-radius: var(--radius-chip); background: var(--bg-selected); color: var(--fg-muted); white-space: nowrap; }
  input { flex: 1; min-width: 0; height: 30px; background: none; border: 0; padding: 0 4px; color: var(--fg); font: inherit; font-size: 14px; outline: none; }
  input::placeholder { color: var(--fg-faint); }
  .action { flex-shrink: 0; height: 24px; padding: 0 10px; background: none; border: 1px solid var(--line); border-radius: var(--radius-ctl); color: var(--fg-muted); font: inherit; font-size: 12px; white-space: nowrap; cursor: pointer; transition: background var(--ease), color var(--ease); }
  .action:hover { background: var(--bg-selected); color: var(--fg); }
  .action:focus-visible { outline: none; box-shadow: 0 0 0 1px var(--accent); }
  .action.danger { color: var(--danger); border-color: var(--danger); }
  .action.danger:hover { background: color-mix(in srgb, var(--danger) 85%, black); border-color: transparent; color: #fff; }
  .chips { display: flex; align-items: center; gap: 4px; padding: 6px 10px; border-bottom: 1px solid var(--line); }
  .chip { background: none; border: 1px solid var(--line); border-radius: 10px; font: inherit; padding: 0 8px; font-size: 11px; color: var(--fg-muted); cursor: pointer; }
  .chip.on { background: var(--bg-selected); border-color: var(--line-focus); color: var(--fg); }
  .tip { margin-left: auto; font-size: 11px; color: var(--fg-muted); }
  .list { max-height: min(420px, calc(var(--app-h, 100vh) * 0.6)); overflow-y: auto; padding: 4px; }
  .item { display: flex; align-items: center; gap: 10px; min-height: var(--row-h); padding: 0 10px; border-radius: var(--radius-ctl); cursor: pointer; min-width: 0; }
  .item.selected { background: var(--bg-selected); }
  .icon { width: 16px; flex-shrink: 0; text-align: center; color: var(--fg-muted); }
  .icon :global(svg) { margin: 0 auto; }
  .label { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; flex-shrink: 1; }
  .hit { color: var(--accent); font-weight: 600; }
  .detail { color: var(--fg-faint); font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; flex: 1; min-width: 0; }
  .badge { font-size: 10px; padding: 0 5px; border-radius: var(--radius-chip); background: var(--bg-selected); color: var(--fg-muted); }
  .hint { margin-left: auto; font-family: var(--font-mono); font-size: 11px; color: var(--fg-faint); white-space: nowrap; }
  kbd { font-family: var(--font-mono); font-size: 11px; }
  .empty { padding: 10px; color: var(--fg-muted); text-align: center; }
</style>
