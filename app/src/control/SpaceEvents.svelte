<script>
  // The last things that the agents of the active Space did or told each other, live.
  import { dateTimeAgo, relativeTime } from "@/git/model.js";
  import { eventAuthor, eventText } from "@/control/spaceEvents.js";

  let { events, unseen = 0, isFolded = false, onSeen, onOpen } = $props();

  const TICK_MS = 30_000;
  let now = $state(Date.now() / 1000);
  const shown = $derived(isFolded ? events.slice(0, 1) : events);

  $effect(() => {
    events;
    now = Date.now() / 1000;
    const timer = setInterval(() => (now = Date.now() / 1000), TICK_MS);
    return () => clearInterval(timer);
  });
</script>

<div class="events" role="presentation" onpointerenter={() => { if (unseen) onSeen(); }}>
  {#each shown as event, i (event.id)}
    <button class:is-new={i < unseen} title={`${dateTimeAgo(event.at, now)}\n${eventAuthor(event)}: ${eventText(event)}`} onclick={() => { onSeen(); onOpen(event); }}>
      <span class="head"><b>{eventAuthor(event)}</b><span class="when">{relativeTime(event.at, now)}</span></span>
      {#if eventText(event)}<span class="what">{eventText(event)}</span>{/if}
    </button>
  {/each}
</div>

<style>
  .events { flex: 1; min-height: 0; overflow-y: auto; font-size: 11px; color: var(--fg-muted); }
  button { display: flex; flex-direction: column; width: 100%; padding: 3px 12px; border: 0; border-left: 2px solid transparent; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  button:hover { background: var(--bg-hover); }
  .is-new { border-left-color: var(--accent); }
  .head { display: flex; justify-content: space-between; gap: 6px; min-width: 0; }
  b { overflow: hidden; font-weight: 600; color: var(--fg); text-overflow: ellipsis; white-space: nowrap; }
  .when { flex-shrink: 0; }
  .what { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
