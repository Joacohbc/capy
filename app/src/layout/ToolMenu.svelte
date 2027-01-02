<script>
  // A button of a bar with its menu. An entry that cannot be used says why instead of hiding.
  import Icon from "@/lib/Icon.svelte";
  import { fitMenu } from "@/lib/menuPosition.js";

  /**
   * `entries`: `{ id, icon, label, why?, separated?, active?, choice?, run }`; of those with `choice`, one
   * is in use. `heading`: the button is the title of a side bar, with the name of what it shows.
   */
  let { icon = null, label = "", title, entries, active = false, live = false, compact = false, heading = false } = $props();

  let button;
  let menuEl = $state(null);
  let at = $state(null);

  function toggle() {
    if (at) return close(true);
    const { left, bottom } = button.getBoundingClientRect();
    at = { x: left, y: bottom + 4 };
  }

  function close(hasFocus = false) {
    at = null;
    if (hasFocus) button?.focus({ preventScroll: true });
  }

  function pick(entry) {
    if (entry.why) return;
    // The entry may open nothing: what it opens takes the focus after this.
    close(true);
    entry.run();
  }

  const focusFirst = (node) => node.querySelector("button")?.focus({ preventScroll: true });

  function keys(e) {
    const items = [...menuEl.querySelectorAll("button")];
    const index = items.indexOf(document.activeElement);
    const next = { ArrowDown: index + 1, ArrowUp: Math.max(index, 0) - 1, Home: 0, End: -1 }[e.key];
    if (next === undefined && e.key !== "Escape" && e.key !== "Tab") return;
    e.stopPropagation();
    // Tab goes on from the button to what is next to it.
    if (e.key === "Tab") return close(true);
    e.preventDefault();
    if (next === undefined) return close(true);
    items.at(next % items.length)?.focus();
  }

  const isOutside = (e) => at && !button.contains(e.target) && !menuEl?.contains(e.target);
</script>

<!-- A click gives the focus to what it presses after this; the empty bar would leave it nowhere.
     The window also loses it to an iframe, which must keep it. -->
<svelte:window onmousedown={(e) => isOutside(e) && close(true)} onfocusin={(e) => isOutside(e) && close()} onblur={() => at && close(menuEl?.contains(document.activeElement))} />

<!-- Its tooltip would cover the first entries. -->
<button bind:this={button} class="tool" class:compact class:heading class:on={active || at} title={at || heading ? undefined : title} aria-label={heading ? `${label}. ${title}` : title} aria-haspopup="menu" aria-expanded={at ? "true" : "false"} onclick={toggle}>
  {#if icon}<Icon name={icon} size={compact ? 18 : 14} />{/if}{#if label && !compact}<span class="label">{label}</span>{/if}{#if live}<span class="live"></span>{/if}{#if !compact}<Icon name="chevronDown" size={12} />{/if}
</button>

{#if at}
  <div class="menu" bind:this={menuEl} use:fitMenu={at} use:focusFirst role="menu" aria-label={title} tabindex="-1" onkeydown={keys}>
    {#each entries as entry (entry.id)}
      <button role={entry.choice ? "menuitemradio" : "menuitem"} aria-checked={entry.choice ? Boolean(entry.active) : undefined} class:separated={entry.separated} class:current={entry.active} aria-disabled={entry.why ? "true" : undefined} onclick={() => pick(entry)}>
        <Icon name={entry.icon} size={14} />
        <span class="text"><span>{entry.label}</span><small hidden={!entry.why}>{entry.why ?? ""}</small></span>
        {#if entry.choice && entry.active}<span class="check"><Icon name="check" size={14} /></span>{/if}
      </button>
    {/each}
  </div>
{/if}

<style>
  .tool { display: flex; align-items: center; gap: 6px; flex-shrink: 0; height: 28px; padding: 0 8px; border: 0; border-radius: var(--radius-ctl); background: none; color: var(--fg-muted); cursor: pointer; font: inherit; font-size: 12px; white-space: nowrap; transition: background var(--ease), color var(--ease); }
  .tool.compact { justify-content: center; min-width: 40px; height: 40px; padding: 0 6px; }
  .label { overflow: hidden; text-overflow: ellipsis; }
  .tool.heading { flex-shrink: 1; min-width: 0; gap: 4px; padding: 0 6px; color: var(--fg); font-size: 13px; font-weight: 600; }
  .tool.heading :global(svg) { flex: none; }
  .tool:hover { color: var(--fg); background: var(--bg-hover); }
  .tool.on { color: var(--fg); background: var(--bg-selected); }
  .live { width: 6px; height: 6px; border-radius: 50%; background: var(--success); }
  .menu { position: fixed; z-index: 200; display: flex; flex-direction: column; box-sizing: border-box; min-width: 200px; max-width: min(300px, calc(100vw - 16px)); padding: 4px; border: 1px solid var(--line); border-radius: var(--radius-card); background: var(--bg-raised); box-shadow: var(--shadow-pop); }
  .menu button { display: flex; align-items: center; gap: 8px; min-height: 28px; padding: 4px 8px; border: 0; border-radius: var(--radius-chip); background: none; color: var(--fg); font: inherit; font-size: 12px; text-align: left; cursor: pointer; }
  .menu button:hover, .menu button:focus-visible { background: var(--bg-hover); outline: none; }
  .menu button.current { background: var(--bg-selected); }
  .menu button[aria-disabled] { color: var(--fg-faint); cursor: default; }
  .text { display: flex; flex: 1; flex-direction: column; min-width: 0; }
  .check { display: grid; flex: none; color: var(--fg-muted); }
  small { font-size: 11px; color: var(--fg-muted); }
  .menu button.separated { position: relative; margin-top: 9px; }
  .separated::before { content: ""; position: absolute; inset: -5px 6px auto; height: 1px; background: var(--line); }
  :global(html.web-touch) .menu button, :global(html.web-touch) .tool.heading { min-height: 40px; }
</style>
