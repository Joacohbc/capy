<script>
  // The last things that the agents of the active Space did or told each other, live.
  import { dateTimeAgo, relativeTime } from "@/git/model.js";
  import { t } from "@/lib/i18n.js";
  import { dayTitle, eventAuthor, eventText, filterEvents, filterOptions, groupEvents, groupText, plainText } from "@/control/spaceEvents.js";

  let {
    events,
    unseen = 0,
    isFolded = false,
    filter = "all",
    limit = null,
    /** The title of each day over its groups. */
    hasDays = false,
    onFilter = () => {},
    onSeen = () => {},
    onOpen = () => {},
    onAll = () => {},
  } = $props();

  const TICK_MS = 30_000;
  const filters = filterOptions();
  let now = $state(Date.now() / 1000);
  /** Events of the open groups: a group can lose its oldest one, which gives it its id. */
  let expanded = $state.raw(new Set());

  const filtered = $derived(filterEvents(events, filter));
  const groups = $derived(groupEvents(filtered));
  const newSet = $derived(new Set(events.slice(0, unseen).map((event) => event.id)));
  const shown = $derived(isFolded ? groups.slice(0, 1) : limit == null ? groups : groups.slice(0, limit));
  const showAll = $derived(!isFolded && limit != null && filtered.length > 0);
  const isNewGroup = (group) => group.events.some((event) => newSet.has(event.id));
  const isExpanded = (group) => group.count > 1 && group.events.some((event) => expanded.has(event.id));

  $effect(() => {
    void events;
    now = Date.now() / 1000;
    const timer = setInterval(() => (now = Date.now() / 1000), TICK_MS);
    return () => clearInterval(timer);
  });

  function openGroup(group) {
    onSeen();
    if (group.count > 1) {
      const ids = new Set(group.events.map((event) => event.id));
      expanded = isExpanded(group) ? new Set([...expanded].filter((id) => !ids.has(id))) : new Set([...expanded, ...ids]);
      return;
    }
    onOpen(group.events[0]);
  }

  function openEvent(event) {
    onSeen();
    onOpen(event);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="activity-events" onpointerenter={() => { if (unseen) onSeen(); }}>
  {#if !isFolded}
    <div class="chips" role="group" aria-label={t("Filtrar la actividad")}>
      {#each filters as { value, label } (value)}
        <button class="chip" class:on={filter === value} aria-pressed={filter === value ? "true" : "false"} onclick={() => onFilter(value)}>{label}</button>
      {/each}
    </div>
  {/if}
  <div class="events" role="presentation">
    {#each shown as group, i (group.id)}
      <div class="group">
        {#if hasDays && group.day !== shown[i - 1]?.day}<h3>{dayTitle(group.events[0].at, now)}</h3>{/if}
        <button
          class="row"
          class:is-new={isNewGroup(group)}
          data-group
          aria-expanded={group.count > 1 ? (isExpanded(group) ? "true" : "false") : undefined}
          title={`${dateTimeAgo(group.events[0].at, now)}\n${eventAuthor(group.events[0])}: ${groupText(group)}`}
          onclick={() => openGroup(group)}
        >
          <span class="head"><b>{eventAuthor(group.events[0])}</b><span class="when">{relativeTime(group.events[0].at, now)}</span></span>
          <span class="what">{groupText(group)}</span>
        </button>
        {#each isExpanded(group) ? group.events : [] as event (event.id)}
          <button
            class="event"
            class:is-new={newSet.has(event.id)}
            data-event
            title={`${dateTimeAgo(event.at, now)}\n${eventAuthor(event)}: ${plainText(eventText(event))}`}
            onclick={() => openEvent(event)}
          >
            <span class="head"><b>{eventAuthor(event)}</b><span class="when">{relativeTime(event.at, now)}</span></span>
            <span class="what">{plainText(eventText(event))}</span>
          </button>
        {/each}
      </div>
    {/each}
    {#if !shown.length}
      <p class="empty">{t("Nada por aquí todavía")}</p>
    {/if}
  </div>
  {#if showAll}
    <button class="all" onclick={onAll}>{t("Ver todo ({n})", { n: filtered.length })}</button>
  {/if}
</div>

<style>
  .activity-events { display: flex; flex-direction: column; min-height: 0; flex: 1; }
  .chips { display: flex; flex-wrap: wrap; align-items: center; gap: 1px; padding: 4px 8px; }
  .chip { height: 22px; padding: 0 6px; border: 0; border-radius: var(--radius-chip); background: none; color: var(--fg-muted); font: inherit; font-size: 11px; cursor: pointer; }
  .chip:hover { color: var(--fg); }
  .chip.on { background: var(--bg-selected); color: var(--fg); }
  .events { flex: 1; min-height: 0; overflow-y: auto; font-size: 11px; color: var(--fg-muted); }
  .row, .event { display: flex; flex-direction: column; width: 100%; padding: 4px 12px; border: 0; border-left: 2px solid transparent; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .event { padding-left: 24px; }
  .row:hover, .event:hover { background: var(--bg-hover); }
  .is-new { border-left-color: var(--accent); }
  .head { display: flex; justify-content: space-between; gap: 6px; min-width: 0; }
  b { overflow: hidden; font-weight: 600; color: var(--fg); text-overflow: ellipsis; white-space: nowrap; }
  .when { flex-shrink: 0; font-variant-numeric: tabular-nums; }
  .what { display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; line-height: 1.35; }
  h3 { margin: 12px 12px 4px; font-size: 1em; font-weight: 600; color: var(--fg-faint); }
  .empty { margin: 0; padding: 8px 12px; color: var(--fg-faint); }
  /* In sight when the section is shorter than its rows. */
  .all { position: sticky; bottom: 0; display: block; width: 100%; padding: 5px 12px; border: 0; background: var(--bg-app); color: var(--accent); font: inherit; font-size: 11px; text-align: left; cursor: pointer; }
  .all:hover { background: var(--bg-hover); }
  :global(html.web-touch) .row, :global(html.web-touch) .event { min-height: 36px; justify-content: center; }
  :global(html.web-touch) .chip { min-height: 32px; }
</style>
