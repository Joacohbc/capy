<script>
  import { visibleHeight } from "@/lib/viewport.js";
  // Dropdown that always opens with a search field; replaces native <select> (GTK popups ignore the theme
  // and cannot be filtered). Options: strings or { value, label, hint }.
  import { tick } from "svelte";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";

  let { value = "", options = [], placeholder = t("Elegir…"), searchPlaceholder = t("Buscar…"), id = undefined, wide = false, allowCustom = false, customHint = t("ref"), onChange = () => {} } = $props();

  const MAX_VISIBLE = 300;
  const POPUP_MAX_HEIGHT = 320;

  const items = $derived(options.map((o) => (typeof o === "string" ? { value: o, label: o } : { ...o, label: o.label ?? o.value })));
  const current = $derived(items.find((o) => o.value === value) ?? (allowCustom && value ? { value, label: value } : null));

  let open = $state(false);
  let query = $state("");
  let selected = $state(0);
  let button;
  let input;
  let list;
  let popup = $state({ left: 0, top: 0, width: 0, above: false });

  const filtered = $derived.by(() => {
    const trimmed = query.trim();
    const words = trimmed.toLowerCase().split(/\s+/).filter(Boolean);
    const hits = words.length ? items.filter((o) => words.every((w) => `${o.label} ${o.hint ?? ""}`.toLowerCase().includes(w))) : items;
    const sliced = hits.slice(0, MAX_VISIBLE);
    if (allowCustom && trimmed && !items.some((o) => o.value === trimmed)) {
      return [{ value: trimmed, label: trimmed, hint: customHint }, ...sliced];
    }
    return sliced;
  });

  async function show() {
    const rect = button.getBoundingClientRect();
    const below = visibleHeight() - rect.bottom;
    const above = below < Math.min(POPUP_MAX_HEIGHT, 200) && rect.top > below;
    popup = { left: rect.left, top: above ? rect.top - 4 : rect.bottom + 4, width: Math.max(rect.width, 220), above };
    query = "";
    open = true;
    selected = Math.max(0, items.findIndex((o) => o.value === value));
    await tick();
    input?.focus();
    scrollToSelected();
  }

  function close(refocus = true) {
    open = false;
    if (refocus) button?.focus();
  }

  function pick(item) {
    close();
    if (item && item.value !== value) onChange(item.value);
  }

  function scrollToSelected() {
    list?.children[selected]?.scrollIntoView({ block: "nearest" });
  }

  function onKeyDown(e) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const step = e.key === "ArrowDown" ? 1 : -1;
      selected = (selected + step + filtered.length) % Math.max(filtered.length, 1);
      tick().then(scrollToSelected);
    } else if (e.key === "Enter") {
      e.preventDefault();
      pick(filtered[selected]);
    } else if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      close();
    }
  }

  function onButtonKey(e) {
    if (e.key === "ArrowDown" || e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      show();
    }
  }
</script>

<button {id} type="button" class="combo" class:wide class:open bind:this={button} onclick={() => (open ? close() : show())} onkeydown={onButtonKey} aria-haspopup="listbox" aria-expanded={open}>
  <span class="value" class:empty={!current}>{current?.label ?? placeholder}</span>
  <Icon name="chevronDown" size={13} />
</button>

{#if open}
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <div class="backdrop" onmousedown={() => close(false)}></div>
  <div class="popup" class:above={popup.above} style="left:{popup.left}px;top:{popup.top}px;width:{popup.width}px;max-height:{POPUP_MAX_HEIGHT}px">
    <div class="search">
      <Icon name="search" size={13} />
      <input bind:this={input} bind:value={query} oninput={() => (selected = 0)} onkeydown={onKeyDown} placeholder={searchPlaceholder} spellcheck="false" />
    </div>
    <div class="list" role="listbox" bind:this={list}>
      {#each filtered as item, i (item.value)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div class="item" class:selected={i === selected} class:current={item.value === value} role="option" tabindex="-1" aria-selected={item.value === value} onmousemove={() => (selected = i)} onclick={() => pick(item)}>
          <span class="label">{item.label}</span>
          {#if item.hint}<span class="hint">{item.hint}</span>{/if}
        </div>
      {:else}
        <div class="none">{t("Sin resultados")}</div>
      {/each}
    </div>
  </div>
{/if}

<style>
  .combo { display: inline-flex; align-items: center; gap: 8px; height: 28px; min-width: 0; max-width: 100%; padding: 0 8px 0 10px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); color: var(--fg); font: inherit; cursor: pointer; transition: border-color var(--ease); }
  .combo.wide { width: 100%; }
  .combo:hover, .combo.open, .combo:focus-visible { border-color: var(--line-focus); outline: none; }
  .combo :global(svg) { flex-shrink: 0; color: var(--fg-muted); }
  .value { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-align: left; }
  .value.empty { color: var(--fg-muted); }
  .backdrop { position: fixed; inset: 0; z-index: 80; }
  .popup { position: fixed; z-index: 81; display: flex; flex-direction: column; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); box-shadow: var(--shadow-pop); overflow: hidden; }
  .popup.above { transform: translateY(-100%); flex-direction: column-reverse; }
  .search { display: flex; align-items: center; gap: 6px; padding: 0 10px; height: 32px; flex-shrink: 0; border-bottom: 1px solid var(--line); color: var(--fg-faint); }
  .popup.above .search { border-bottom: 0; border-top: 1px solid var(--line); }
  .search input { flex: 1; min-width: 0; height: 100%; background: none; border: 0; outline: none; color: var(--fg); font: inherit; padding: 0; }
  .search input::placeholder { color: var(--fg-faint); }
  .list { overflow-y: auto; padding: 4px; min-height: 0; }
  .item { display: flex; align-items: center; gap: 8px; height: 28px; padding: 0 8px; border-radius: var(--radius-chip); cursor: pointer; white-space: nowrap; }
  .item.selected { background: var(--bg-hover); }
  .item.current .label { color: var(--accent); }
  .label { overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .hint { margin-left: auto; font-size: 11px; color: var(--fg-faint); }
  .none { padding: 8px; color: var(--fg-muted); font-size: 12px; }
</style>
