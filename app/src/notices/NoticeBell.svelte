<script>
  // The last notices of the agents, for who was not looking (D76).
  import Icon from "@/lib/Icon.svelte";
  import { dateTimeAgo } from "@/git/model.js";
  import { t } from "@/lib/i18n.js";

  let { notices, unseen = 0, placeOf, onOpen, onSeen, onClear, compact = false } = $props();

  const ICONS = { message: "chat", question: "question", agent: "agents" };
  let isOpen = $state(false);
  let button = $state();
  let place = $state({ top: 0, right: 0 });
  /** Those that were new when it was opened stay marked until it is closed. */
  let fresh = $state.raw(new Set());

  export function open() {
    const box = button.getBoundingClientRect();
    place = { top: box.bottom + 4, right: Math.max(8, innerWidth - box.right) };
    fresh = new Set(notices.slice(0, unseen).map((notice) => notice.id));
    isOpen = true;
    onSeen();
  }

  function leave() {
    isOpen = false;
    onSeen();
  }

  function close() {
    leave();
    button?.focus();
  }

  function go(notice) {
    leave();
    onOpen(notice);
  }

  let panel = $state();
  const focusIn = (node) => node.focus();

  function clear() {
    // Its button goes away with the notices.
    panel?.focus();
    onClear();
  }
</script>

<!-- The palette or a dialog opened over it takes the keyboard, and it goes away. -->
<svelte:window onkeydown={(e) => isOpen && e.key === "Escape" && (e.stopPropagation(), close())} onfocusin={(e) => isOpen && e.target !== button && !panel?.contains(e.target) && leave()} />

<button bind:this={button} class="bell" class:compact class:on={isOpen} aria-haspopup="dialog" aria-expanded={isOpen} title={t("Avisos de los agentes")} aria-label={unseen ? t("Avisos de los agentes: {n} sin ver", { n: unseen }) : t("Avisos de los agentes")} onclick={() => (isOpen ? close() : open())}>
  <Icon name="bell" size={14} />{#if unseen}<span class="count">{unseen > 99 ? "99+" : unseen}</span>{/if}
</button>

{#if isOpen}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="notices-behind" onclick={close}></div>
  <div bind:this={panel} class="notices-panel" class:compact role="dialog" aria-label={t("Avisos de los agentes")} tabindex="-1" style:top="{place.top}px" style:right={compact ? null : `${place.right}px`} use:focusIn>
    <header>
      <h2>{t("Avisos")}</h2>
      {#if notices.length}<button class="clear" onclick={clear}>{t("Vaciar")}</button>{/if}
    </header>
    {#if notices.length}
      <ul>
        {#each notices as notice, at (notice.id)}
          {@const from = placeOf(notice)}
          <li>
            <button class="notice" class:fresh={at < unseen || fresh.has(notice.id)} disabled={!from} onclick={() => go(notice)}>
              <Icon name={ICONS[notice.kind] ?? "bell"} size={14} />
              <span class="told">
                <span class="title">{notice.title}</span>
                {#if notice.text}<span class="text">{notice.text}</span>{/if}
                <span class="from">{from ? `${from.space} › ${from.tab}` : t("Su pestaña ya no está abierta")} · {dateTimeAgo(notice.at)}</span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <p>{t("Aquí quedan los avisos y preguntas de los agentes, también si no estabas mirando.")}</p>
    {/if}
  </div>
{/if}

<style>
  .bell { position: relative; display: flex; align-items: center; justify-content: center; flex-shrink: 0; height: 28px; padding: 0 10px; border: 0; border-radius: var(--radius-ctl); background: none; color: var(--fg-muted); cursor: pointer; transition: background var(--ease), color var(--ease); }
  .bell.compact { min-width: 40px; height: 40px; padding: 0 6px; }
  .bell:hover { color: var(--fg); background: var(--bg-hover); }
  .bell.on { color: var(--fg); background: var(--bg-selected); }
  .count { margin-left: 4px; color: var(--accent); font-size: 11px; font-weight: 600; }
  .notices-behind { position: fixed; inset: 0; z-index: 45; }
  .notices-panel { position: fixed; z-index: 46; display: flex; flex-direction: column; width: 360px; max-height: min(520px, 70vh); border: 1px solid var(--line); border-radius: var(--radius-card); background: var(--bg-raised); color: var(--fg); box-shadow: var(--shadow-pop); outline: none; }
  .notices-panel.compact { left: 8px; right: 8px; width: auto; }
  header { display: flex; align-items: center; justify-content: space-between; padding: 8px 8px 8px 14px; border-bottom: 1px solid var(--line); }
  h2 { margin: 0; font-size: 13px; font-weight: 600; }
  .clear { min-height: 28px; padding: 0 10px; border: 0; border-radius: var(--radius-ctl); background: none; color: var(--fg-muted); font: inherit; font-size: 12px; cursor: pointer; }
  .clear:hover { background: var(--bg-hover); color: var(--fg); }
  ul { margin: 0; padding: 4px; overflow-y: auto; list-style: none; }
  .notice { display: flex; gap: 10px; width: 100%; padding: 8px 10px; border: 0; border-radius: var(--radius-ctl); background: none; color: var(--fg-muted); font: inherit; text-align: left; cursor: pointer; }
  .notice:hover:not(:disabled) { background: var(--bg-hover); }
  .notice:disabled { cursor: default; }
  .notice.fresh .title { color: var(--accent); }
  .told { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .title { color: var(--fg); font-weight: 600; overflow-wrap: anywhere; }
  .text { display: -webkit-box; overflow: hidden; color: var(--fg); overflow-wrap: anywhere; white-space: pre-line; -webkit-box-orient: vertical; -webkit-line-clamp: 4; line-clamp: 4; }
  .from { font-size: 11px; }
  p { margin: 0; padding: 14px; color: var(--fg-muted); font-size: 12px; }
  button:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
  :global(html.web-touch) .clear { min-height: 40px; }
</style>
