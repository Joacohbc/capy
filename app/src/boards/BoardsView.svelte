<script>
  // The boards that the agents showed in this Space, with the ones out of date apart.
  import { t } from "@/lib/i18n.js";
  import Icon from "@/lib/Icon.svelte";
  import { DEFAULT_AGENTS, agentIconUrl } from "@/agents/agents.js";
  import { boardTime } from "@/boards/history.js";
  import { isExpired } from "@/boards/expiry.js";
  import { dateTime, dateTimeAgo } from "@/git/model.js";

  const MINUTE = 60_000;

  let { boards = null, shown = null, onOpen, onDelete = null } = $props();

  let now = $state(Date.now());
  let listEl;
  let expiredOpen = $state(false);

  const active = $derived((boards ?? []).filter((board) => !isExpired(board, now)));
  const expired = $derived((boards ?? []).filter((board) => isExpired(board, now)));

  /** A minute, or less if a board expires before. */
  const tickDelay = (list, at) => Math.min(MINUTE, ...list.filter((board) => board.expires > at).map((board) => board.expires - at));

  $effect(() => {
    const list = boards;
    if (!list?.length) return;
    let timer;
    const tick = () => {
      const at = Date.now();
      now = at;
      timer = setTimeout(tick, tickDelay(list, at));
    };
    tick();
    return () => clearTimeout(timer);
  });

  export const focus = () => listEl.querySelector("button")?.focus();

  function agentLabel(agent) {
    return DEFAULT_AGENTS.find((one) => one.name === agent)?.label ?? agent;
  }

  function rowButtons() {
    return [...(listEl?.querySelectorAll("button[data-board]") ?? [])];
  }

  function onRowKey(e, board) {
    if (e.key === "Enter") {
      e.preventDefault();
      onOpen(board);
      return;
    }
    if (e.key === "Delete" && onDelete) {
      e.preventDefault();
      onDelete(board);
      return;
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const buttons = rowButtons();
    const at = buttons.indexOf(e.currentTarget);
    if (e.key === "ArrowDown") buttons[at + 1]?.focus();
    else buttons[at - 1]?.focus();
  }
</script>

{#snippet boardRow(board)}
  <div class="item">
  <button
    class="row"
    data-board={board.id}
    aria-current={shown?.has(board.id) ? "true" : undefined}
    onclick={() => onOpen(board)}
    onkeydown={(e) => onRowKey(e, board)}
  >
    <span class="board-icon"><Icon name="board" size={14} /></span>
    <span class="text">
      <span class="name">{board.title}</span>
      {#if board.description}<span class="desc" title={board.description}>{board.description}</span>{/if}
      <span class="details">
        {#if board.agent != null}
          <span class="detail agent">
            <img src={agentIconUrl(DEFAULT_AGENTS, board.agent)} alt="" />
            <span>{agentLabel(board.agent)}</span>
          </span>
        {/if}
        <span class="detail">{t("Creado: {time}", { time: dateTimeAgo(boardTime(board.id), now / 1000) })}</span>
        {#if board.updated}
          <span class="detail">{t("Cambió: {time}", { time: dateTimeAgo(board.updated / 1000, now / 1000) })}</span>
        {/if}
        {#if board.expires}
          <span class="detail">
            {isExpired(board, now)
              ? t("Venció: {time}", { time: dateTime(board.expires / 1000, { now: now / 1000 }) })
              : t("Vence: {time}", { time: dateTime(board.expires / 1000, { now: now / 1000 }) })}
          </span>
        {/if}
      </span>
    </span>
  </button>
  {#if onDelete}
    <button class="delete" title={t("Borrar el tablero")} aria-label={t("Borrar el tablero «{title}»", { title: board.title })} onclick={() => onDelete(board)}><Icon name="trash" size={14} /></button>
  {/if}
  </div>
{/snippet}

<div class="boards">
  <div class="list" bind:this={listEl}>
    {#if boards === null}
      <div class="state">{t("Solo en los espacios de esta máquina")}</div>
    {:else if !boards.length}
      <div class="state">{t("Ningún agente mostró un tablero en este espacio")}</div>
    {:else}
      <div class="groups">
        {#if active.length}
          <div class="rows">
            {#each active as board (board.id)}
              {@render boardRow(board)}
            {/each}
          </div>
        {/if}
        {#if expired.length}
          <div class="group">
            <button class="group-head" aria-expanded={expiredOpen} onclick={() => (expiredOpen = !expiredOpen)}>
              <span class="chevron"><Icon name={expiredOpen ? "chevronDown" : "chevronRight"} size={12} /></span>
              <span class="group-title">{t("Vencidos")}</span>
              <span class="count">{expired.length}</span>
            </button>
            {#if expiredOpen}
              <div class="rows">
                {#each expired as board (board.id)}
                  {@render boardRow(board)}
                {/each}
              </div>
            {/if}
          </div>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .boards { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .list { flex: 1; min-height: 0; overflow-y: auto; overflow-x: hidden; padding: 0 6px 8px; }
  .state { padding: 8px 4px; font-size: 11px; color: var(--fg-muted); }
  .group { margin-bottom: 4px; }
  .group-head { display: flex; align-items: center; gap: 6px; width: 100%; height: var(--list-row, 26px); padding: 0 8px; background: none; border: 0; border-radius: var(--radius-ctl); color: var(--fg-muted); font: inherit; font-size: 11px; font-weight: 600; text-align: left; cursor: pointer; }
  .group-head:hover { background: var(--bg-hover); color: var(--fg); }
  .chevron { width: 12px; flex: none; display: grid; place-items: center; color: var(--fg-muted); }
  .group-title { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .count { font-size: 10px; padding: 0 6px; border-radius: 8px; background: var(--bg-selected); color: var(--fg-muted); font-variant-numeric: tabular-nums; }
  .row { display: flex; align-items: flex-start; gap: 6px; width: 100%; min-height: var(--list-row, 28px); padding: 4px 8px; background: none; border: 0; border-radius: var(--radius-ctl); color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .item { position: relative; }
  .delete { position: absolute; top: 4px; right: 4px; display: grid; place-items: center; width: 24px; height: 24px; padding: 0; border: 0; border-radius: var(--radius-chip); background: var(--bg-raised); color: var(--fg-muted); cursor: pointer; opacity: 0; }
  .item:hover .delete, .item:focus-within .delete { opacity: 1; }
  .delete:hover, .delete:focus-visible { color: var(--danger); outline: none; }
  .delete:focus-visible { outline: 1px solid var(--accent); }
  :global(html.web-touch) .delete { width: 40px; height: 40px; background: none; opacity: 1; }
  :global(html.web-touch) .row { padding-right: 48px; }
  .row:hover { background: var(--bg-hover); }
  .row:focus-visible, .group-head:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
  .row[aria-current="true"] { background: var(--bg-selected); }
  .board-icon { display: grid; place-items: center; flex: none; margin-top: 1px; color: var(--kind-board); }
  .text { display: flex; flex-direction: column; gap: 1px; min-width: 0; flex: 1; }
  .name { font-size: 12px; color: var(--fg); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .desc { font-size: 11px; color: var(--fg-muted); display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  .details { display: flex; flex-direction: column; font-size: 10px; line-height: 1.35; color: var(--fg-faint); }
  .detail { display: flex; align-items: center; gap: 4px; min-width: 0; }
  .detail.agent img { width: 12px; height: 12px; display: block; flex: none; }
</style>
