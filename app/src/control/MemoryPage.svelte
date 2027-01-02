<script>
  // What one thing of the memory says. An agent wrote it: it is shown as a message of the chat.
  import ChatText from "@/chat/ChatText.svelte";
  import { resultsOf, STATES, withAddresses } from "@/control/memoryView.js";
  import { dateTime } from "@/git/model.js";
  import { t } from "@/lib/i18n.js";

  let {
    /** `{ kind, name, data }`, or `{ why }` if it could not be read. */
    page,
    canEdit = false,
    themeTick = 0,
    pictureOf,
    onAsset,
    onOpenPath,
    onNotice,
  } = $props();

  /** In the time of the user; one that is not a date stays as it is. */
  const timeOf = (at) => dateTime(Date.parse(at) / 1000) || at;
  const whoOf = (by) => by?.guest ?? by?.agent ?? null;
</script>

<div class="page">
  {#if page.why}
    <p class="error" role="alert">{page.why}</p>
  {:else if page.kind === "topic"}
    <ChatText text={withAddresses(page.data.text)} {themeTick} {pictureOf} {onAsset} {onOpenPath} {onNotice} />
    {#if page.data.cut}<p class="none">{canEdit && page.data.isNote ? t("El texto sigue: ábrelo como nota para verlo entero.") : t("El texto sigue: aquí solo se ve el principio.")}</p>{/if}
  {:else if page.kind === "decision"}
    {#if page.data.by}<p class="meta">{page.data.by}</p>{/if}
    {#if page.data.replaced}<p class="meta">{t("La reemplazó {id}", { id: page.data.replaced })}</p>{/if}
    <ChatText text={page.data.text} {themeTick} {onOpenPath} {onNotice} />
  {:else if page.kind === "task"}
    <p class="meta">{page.name} · {STATES[page.data.state]?.() ?? page.data.state}{whoOf(page.data.by) ? ` · ${whoOf(page.data.by)}` : ""}</p>
    <ChatText text={String(page.data.text ?? "")} {themeTick} {onOpenPath} {onNotice} />
  {:else}
    {#each resultsOf(page.data) as result, i (i)}
      <article>
        <p class="meta">{[timeOf(result.at), result.branch, result.commit?.slice(0, 8)].filter(Boolean).join(" · ")}</p>
        <ChatText text={String(result.summary ?? "")} {themeTick} {onOpenPath} {onNotice} />
        {#if result.files?.length}
          <details>
            <summary>{t("Archivos que cambió: {n}", { n: result.files.length + (result.more ?? 0) })}</summary>
            <ul>{#each result.files as file (file)}<li>{file}</li>{/each}</ul>
          </details>
        {/if}
      </article>
    {/each}
  {/if}
</div>

<style>
  .page { max-width: 760px; }
  .none, .meta { margin: 0 0 6px; color: var(--fg-muted); }
  .meta { font-size: 0.9em; }
  .error { margin: 0; color: var(--danger); }
  article + article { margin-top: 12px; padding-top: 12px; border-top: 1px solid var(--line); }
  summary { color: var(--fg-muted); cursor: pointer; }
  ul { margin: 4px 0 0; padding-left: 18px; font-family: var(--font-mono); font-size: 0.9em; overflow-wrap: anywhere; }
  @media (pointer: coarse) {
    summary { min-height: 40px; }
  }
</style>
