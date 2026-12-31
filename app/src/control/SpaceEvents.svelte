<script>
  // The last things that the agents of the active Space did or told each other, live.
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { dateTimeAgo, relativeTime } from "@/git/model.js";
  import { eventAuthor, eventText } from "@/control/spaceEvents.js";

  let { events, unseen = 0, onSeen, onOpen } = $props();

  const TICK_MS = 30_000;
  let isOpen = $state(false);
  let now = $state(Date.now() / 1000);

  $effect(() => {
    events;
    now = Date.now() / 1000;
    const timer = setInterval(() => (now = Date.now() / 1000), TICK_MS);
    return () => clearInterval(timer);
  });
  $effect(() => {
    if (isOpen && unseen) onSeen();
  });
</script>

{#snippet line(event)}
  <span class="what"><b>{eventAuthor(event)}</b> {eventText(event)}</span>
  <span class="when">{relativeTime(event.at, now)}</span>
{/snippet}

<div class="events">
  <button class="last" aria-expanded={isOpen} title={t("Actividad de la memoria y mensajes de los agentes de este espacio")} onclick={() => (isOpen = !isOpen)}>
    <Icon name={isOpen ? "chevronDown" : "chevronRight"} size={12} />
    {#if isOpen}<span class="what">{t("Actividad del espacio")}</span>{:else}{@render line(events[0])}{/if}
    {#if unseen}<span class="unseen" aria-label={t("Novedades: {n}", { n: unseen })}>{unseen}</span>{/if}
  </button>
  {#if isOpen}
    <ul>
      {#each events as event (event.id)}<li title={`${dateTimeAgo(event.at, now)}\n${eventAuthor(event)}: ${eventText(event)}`}>{@render line(event)}</li>{/each}
    </ul>
    <button class="open" onclick={onOpen}>{t("Abrir la memoria")}</button>
  {/if}
</div>

<style>
  .events { flex-shrink: 0; padding: 2px 10px 4px; font-size: 11px; color: var(--fg-muted); }
  .last, .open { display: flex; align-items: center; gap: 5px; width: 100%; padding: 3px 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .last:hover, .open:hover { color: var(--fg); }
  .open { width: auto; color: var(--accent); }
  .what { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .what b { font-weight: 600; color: var(--fg); }
  .when { flex-shrink: 0; }
  .unseen { flex-shrink: 0; min-width: 14px; padding: 0 4px; border-radius: 7px; background: var(--accent); color: var(--accent-fg); text-align: center; font-size: 10px; line-height: 14px; }
  ul { max-height: 180px; margin: 0; padding: 0; overflow-y: auto; list-style: none; }
  li { display: flex; gap: 6px; padding: 2px 0; }
</style>
