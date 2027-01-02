<script>
  // The earlier versions of a topic, or of the instructions of the user, to read one and go back to it (D87).
  import { onDestroy, onMount } from "svelte";
  import { dateTimeAgo, relativeTime } from "@/git/model.js";
  import MemoryPage from "@/control/MemoryPage.svelte";
  import { invoke } from "@/lib/ipc.js";
  import { t } from "@/lib/i18n.js";
  import Icon from "@/lib/Icon.svelte";

  let { space, kind, name, now, themeTick = 0, onAsk, onNotice, onOpenPath, onBack } = $props();

  let versions = $state.raw(null);
  let error = $state("");
  let commit = $state(null);
  let page = $state.raw(null);
  let turn = 0;
  const title = $derived(kind === "instructions" ? t("Tus instrucciones") : name);

  let isGone = false;
  onDestroy(() => (isGone = true, turn++));
  onMount(async () => {
    const mine = ++turn;
    const read = await invoke("space_memory_versions", { space, kind, name }).catch((e) => ({ why: String(e) }));
    if (mine !== turn) return;
    if (read.why) return (error = read.why);
    versions = read;
    if (read.length) show(read[0].commit);
  });

  async function show(chosen) {
    const mine = ++turn;
    commit = chosen;
    page = null;
    const read = await invoke("space_memory_version", { space, kind, name, commit: chosen }).then((text) => ({ kind: "topic", data: { text, cut: false, isNote: false } }), (e) => ({ why: String(e) }));
    if (mine === turn) page = read;
  }

  function goBack() {
    const chosen = commit;
    onAsk({
      message: t("¿Volver a esta versión de «{name}»?", { name: title }),
      detail: t("Lo que dice ahora queda como una versión más."),
      action: t("Volver a esta versión"),
      run: async () => {
        const why = await invoke("space_memory_go_back", { space, kind, name, commit: chosen }).then(() => null, (e) => String(e));
        if (why) onNotice(why);
        // Closed meanwhile: what is shown now is another thing.
        else if (!isGone) onBack();
      },
    });
  }
</script>

<section>
  <header>
    <button aria-label={t("Cerrar las versiones")} title={t("Cerrar las versiones")} onclick={onBack}><Icon name="chevronLeft" size={14} /></button>
    <b>{t("Versiones de «{name}»", { name: title })}</b>
    {#if versions && commit && commit !== versions[0].commit && !page?.why}<button class="main" disabled={!page} onclick={goBack}>{t("Volver a esta versión")}</button>{/if}
  </header>
  {#if error}<p class="none error" role="alert">{error}</p>
  {:else if !versions}<p class="none">{t("Cargando…")}</p>
  {:else if !versions.length}<p class="none">{t("Nada todavía")}</p>
  {:else}
    <div class="body">
      <ul aria-label={t("Versiones anteriores")}>
        {#each versions as one, i (one.commit)}
          <li><button class:selected={one.commit === commit} aria-current={one.commit === commit ? "true" : undefined} title={dateTimeAgo(one.at, now)} onclick={() => show(one.commit)}>{i ? relativeTime(one.at, now) : t("La de ahora")} <span>{one.by ?? t("Tú")}</span></button></li>
        {/each}
      </ul>
      <div class="content">
        {#if page}<MemoryPage {page} {themeTick} pictureOf={async () => null} onAsset={() => {}} {onOpenPath} {onNotice} />{:else}<p class="none">{t("Cargando…")}</p>{/if}
      </div>
    </div>
  {/if}
</section>

<style>
  section { display: flex; flex: 1; flex-direction: column; min-width: 0; }
  header { display: flex; align-items: center; gap: 8px; padding: 8px 14px; border-bottom: 1px solid var(--line); }
  b { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  button { padding: 4px 7px; border: 0; border-radius: 6px; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  button:hover { background: var(--bg-hover); }
  button:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
  .main { background: var(--bg-raised); white-space: nowrap; }
  .body { display: flex; flex: 1; flex-direction: column; min-height: 0; }
  ul { flex-shrink: 0; max-height: 30%; margin: 0; padding: 6px; border-bottom: 1px solid var(--line); overflow-y: auto; list-style: none; }
  li button { width: 100%; }
  li span { color: var(--fg-muted); }
  .selected { background: var(--bg-raised); }
  .content { flex: 1; min-height: 0; padding: 12px 14px; overflow-y: auto; font-size: 13px; }
  .none { margin: 8px 14px; color: var(--fg-muted); }
  .error { color: var(--danger); }
  @media (pointer: coarse) {
    button { min-width: 40px; min-height: 40px; }
  }
</style>
