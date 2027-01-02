<script>
  // What the agents of a Space remember (D70, D85): the list on one side, and what each thing says on
  // the other. The user edits a topic in the note editor; here it is archived, deleted, or taken back
  // to an earlier version (D87).
  import { onDestroy, tick, untrack } from "svelte";
  import { dateTimeAgo, relativeTime } from "@/git/model.js";
  import DocsList from "@/control/DocsList.svelte";
  import MemoryVersions from "@/control/MemoryVersions.svelte";
  import MemoryPage from "@/control/MemoryPage.svelte";
  import { assetOf, chosen, idOf, KINDS, labelOf, pictureType, PLAN_STATES, STATES } from "@/control/memoryView.js";
  import { plainText } from "@/control/spaceEvents.js";
  import { invoke } from "@/lib/ipc.js";
  import { t } from "@/lib/i18n.js";
  import Icon from "@/lib/Icon.svelte";

  let {
    /** `{ id, name, folder }`, or null if the Space is of another machine. */
    space = null,
    /** Another value each time that something changed. */
    news = null,
    /** `{ [task]: { percent, text } }` of the tasks in progress. */
    progress = {},
    selected = null,
    canEdit = false,
    focused = false,
    focusTick = 0,
    zoom = 1,
    themeTick = 0,
    onWatch = () => {},
    onSelect = () => {},
    /** Opens a file of the memory: a topic as a note, and the rest as text. */
    onOpen = () => {},
    onInstructions = () => {},
    /** Gives the folders whose projects are shown; and another value when their choice changed. */
    foldersOf = async () => [],
    docsNews = null,
    /** `{ docs, folder }` of a repository, as it is saved; null for the usual. */
    onChooseDocs = () => {},
    /** Asks, and then takes a topic to the repository of `docs`. */
    onMoveTopic = () => {},
    /** `{ message, detail, action, run }`: runs it after the user confirms. */
    onAsk = () => {},
    onOpenPath = () => {},
    onNotice = () => {},
    onFocusRequest = () => {},
  } = $props();

  const TICK_MS = 30_000;
  const isFocused = $derived(focused);
  const spaceId = $derived(space?.id ?? null);
  let root = $state(null);
  let contents = $state.raw(null);
  let shown = $state.raw(null);
  let error = $state("");
  let projects = $state.raw([]);
  let now = $state(Date.now() / 1000);
  /** In a narrow panel there is only room for the list or for the content. */
  let isListing = $state(untrack(() => !selected));
  /** `{ kind, name }` of the text whose earlier versions are shown. */
  let versionsOf = $state.raw(null);
  /** What was just deleted, to bring it back. */
  let deleted = $state.raw(null);
  const keyOf = (kind, name, archived = false) => `${spaceId}/${archived ? "archive/" : ""}${kind}/${name}`;
  let listTurn = 0;
  let showTurn = 0;
  let docsTurn = 0;
  let isChanging = $state(false);
  let isReading = false;
  let isStale = false;

  const current = $derived(contents ? chosen(contents, selected) : null);
  const currentKey = $derived(current ? keyOf(current.kind, current.name, current.archived) : null);
  /** What arrived, only under its own name: the user may have chosen another thing meanwhile. */
  const page = $derived(shown?.key === currentKey ? shown : null);
  const listed = $derived(current && (current.archived ? contents.archived.find((one) => one.kind === current.kind && one.name === current.name) : contents[KINDS.find((one) => one.kind === current.kind).list].find((one) => one.name === current.name)));
  const isEmpty = $derived(contents && !current && !versionsOf);

  $effect(() => (spaceId ? untrack(onWatch) : undefined));
  $effect(() => {
    const timer = setInterval(() => (now = Date.now() / 1000), TICK_MS);
    return () => clearInterval(timer);
  });
  $effect(() => {
    void focusTick;
    if (isFocused && root && !root.contains(document.activeElement)) untrack(() => root.focus({ preventScroll: true }));
  });
  onDestroy(() => (listTurn++, showTurn++, docsTurn++));

  async function loadDocs() {
    const mine = ++docsTurn;
    const folders = await foldersOf();
    if (mine !== docsTurn) return;
    const read = await invoke("project_docs", { folders }).catch((e) => void onNotice(String(e)));
    if (read && mine === docsTurn && JSON.stringify(read) !== JSON.stringify(projects)) projects = read;
  }

  $effect(() => {
    void spaceId;
    untrack(() => {
      listTurn++;
      showTurn++;
      docsTurn++;
      // Those of another Space would take its topics to their repository.
      projects = [];
      isReading = isStale = false;
      contents = shown = versionsOf = deleted = null;
      error = "";
    });
  });
  $effect(() => {
    void docsNews;
    void news;
    void focusTick;
    if (spaceId) untrack(loadDocs);
  });
  $effect(() => {
    void news;
    if (spaceId) untrack(load);
  });
  $effect(() => {
    void contents;
    if (currentKey) untrack(show);
    else shown = null;
  });

  // It may have been taken somewhere from outside, like an event of the Activity.
  $effect(() => {
    if (selected) isListing = false;
  });

  /** One at a time: what changes meanwhile is read once more at the end. */
  async function load() {
    if (isReading) return void (isStale = true);
    const mine = ++listTurn;
    isReading = true;
    const read = await invoke("space_memory_contents", { space }).catch((e) => ({ why: String(e) }));
    if (mine !== listTurn) return;
    isReading = false;
    if (read.why) error = read.why;
    else [contents, error] = [read, ""];
    now = Date.now() / 1000;
    if (isStale) {
      isStale = false;
      load();
    }
  }

  async function show() {
    const mine = ++showTurn;
    const [key, { kind, name, archived = false }] = [currentKey, current];
    const read = await invoke("space_memory_show", { space, kind, name, archived }).catch((e) => ({ why: String(e) }));
    if (mine !== showTurn) return;
    // The same text again would lose the selection and the place of the user.
    const next = { key, kind, name, ...read };
    if (JSON.stringify(shown) !== JSON.stringify(next)) shown = next;
  }

  async function choose(kind, name, archived = false) {
    isListing = false;
    versionsOf = null;
    onSelect({ kind, name, ...(archived ? { archived } : {}) });
    await tick();
    // In a narrow panel the list goes away with what had the focus.
    const nav = root?.querySelector("nav");
    if (nav && getComputedStyle(nav).display === "none") root.querySelector(".back")?.focus();
  }

  async function back() {
    isListing = true;
    await tick();
    root?.querySelector("nav [aria-current]")?.focus();
  }

  /** Of the topic that is shown; another one may have a picture with the same name. */
  async function pictureOf(address) {
    const name = assetOf(address);
    const type = name && pictureType(name);
    if (!type || current?.kind !== "topic") return null;
    const bytes = await invoke("space_memory_picture", { space, topic: current.name, name, archived: current.archived ?? false });
    return new Blob([bytes], { type });
  }

  /** One change at a time. True if it was done, and the user still is in that Space with the list read again. */
  async function change(command, args) {
    if (isChanging) return false;
    isChanging = true;
    const from = spaceId;
    const why = await invoke(command, { space, ...args }).then(() => null, (e) => String(e));
    isChanging = false;
    if (why) onNotice(why);
    if (spaceId !== from) return false;
    await load();
    return !why && spaceId === from;
  }

  /** Only of a task that someone does. */
  const progressOf = (one) => (one?.state === "doing" && progress[one.name]) || null;

  const placeOf = (kind, name, archived) => ({ kind, name, ...(archived ? { archived } : {}) });

  async function archive({ kind, name, archived = false }) {
    const before = currentKey;
    const isDone = await change("space_memory_archive", { kind, name, restore: archived });
    // Meanwhile the user may have chosen another thing.
    if (isDone && (selected === null || keyOf(selected.kind, selected.name, selected.archived) === before)) onSelect(placeOf(kind, name, !archived));
  }

  function remove({ kind, name, archived = false }) {
    const label = labelOf(kind, listed);
    const from = spaceId;
    onAsk({
      message: t("¿Eliminar «{name}» de la memoria?", { name: label }),
      detail: t("Los agentes ya no podrán leerlo. Se puede deshacer, y queda en el historial de git de la memoria: si tenía una clave, cámbiala."),
      action: t("Eliminar"),
      run: async () => {
        if (spaceId === from && (await change("space_memory_delete", { kind, name, archived, undo: false }))) deleted = { kind, name, archived, label };
      },
    });
  }

  async function undoRemove() {
    const undone = deleted;
    const { kind, name, archived } = undone;
    if (!(await change("space_memory_delete", { kind, name, archived, undo: true })) || deleted !== undone) return;
    deleted = null;
    onSelect(placeOf(kind, name, archived));
  }

  function showVersions(kind, name) {
    versionsOf = { kind, name };
    isListing = false;
  }

  const noteHint = () => onNotice(canEdit ? t("Para verlo, abre el tema como nota") : t("Los videos, los audios y los archivos de un tema se abren en la app de escritorio"));
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="memory" class:is-listing={isListing || isEmpty} bind:this={root} tabindex="-1" role="group" aria-label={t("Memoria")} style="zoom:{zoom}" onmousedown={onFocusRequest}>
  {#if !space}
    <p class="empty">{t("La memoria solo existe en los espacios de esta máquina")}</p>
  {:else if !contents}
    <p class="empty" role={error ? "alert" : undefined}>{error || t("Cargando…")}</p>
  {:else}
    <nav aria-label={t("Memoria")}>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="own">
        <button class="instructions" onclick={onInstructions}><Icon name="pencil" size={14} /><span>{t("Tus instrucciones para los agentes")}</span></button>
        <button class="action" title={t("Versiones anteriores de tus instrucciones")} aria-label={t("Versiones anteriores de tus instrucciones")} onclick={() => showVersions("instructions", "")}><Icon name="versions" size={14} /></button>
      </div>
      {#if deleted}
        <p class="deleted" role="status"><span>{t("Se eliminó «{name}»", { name: deleted.label })}</span><button class="action" disabled={isChanging} onclick={undoRemove}>{t("Deshacer")}</button></p>
      {/if}
      <DocsList {projects} onChoose={onChooseDocs} {onOpenPath} />
      {#each KINDS as { kind, list, more, title, about } (kind)}
        <h3>{title()} <span>{contents[list].length + (contents[more] ?? 0)}</span></h3>
        <p class="about">{about()}</p>
        {#each contents[list] as one (one.name)}
          {@const isOn = currentKey === keyOf(kind, one.name)}
          <button class="entry" class:selected={isOn} class:broken={one.broken} aria-current={isOn ? "true" : undefined} onclick={() => choose(kind, one.name)}>
            <span class="title-row">
              <span class="title" class:done={one.state === "done"}>{labelOf(kind, one)}</span>
              <time title={dateTimeAgo(one.at, now)}>{relativeTime(one.at, now)}</time>
            </span>
            {#if one.broken}<span class="last">{t("No se puede leer")}</span>
            {:else if kind === "plan"}<span class="last">{PLAN_STATES[one.state]()}{one.about ? ` · ${plainText(one.about)}` : ""}</span>
            {:else if kind === "task"}<span class="last">{one.name} · {STATES[one.state]()}{progressOf(one) ? ` · ${progressOf(one).percent} %` : ""}{one.by ? ` · ${one.by}` : ""}</span>
            {:else if kind === "decision"}<span class="last">{idOf(kind, one.name)}{one.by ? ` · ${one.by}` : ""}</span>
            {:else if kind === "conversation"}{#if one.by && one.by !== labelOf(kind, one)}<span class="last">{one.by}</span>{/if}
            {:else if one.about}<span class="last">{plainText(one.about)}</span>{/if}
          </button>
        {:else}
          <p class="none">{t("Nada todavía")}</p>
        {/each}
        {#if contents[more]}<p class="none">{t("y {n} más, en la misma carpeta", { n: contents[more] })}</p>{/if}
      {/each}
      {#if contents.archived?.length}
        <details class="archived" open={current?.archived}>
          <summary>{t("Archivados ({n})", { n: contents.archived.length + contents.moreArchived })}</summary>
          <p class="about">{t("Los agentes no los leen al empezar")}</p>
          {#each contents.archived as one (`${one.kind}/${one.name}`)}
            {@const isOn = currentKey === keyOf(one.kind, one.name, true)}
            <button class="entry" class:selected={isOn} class:broken={one.broken} aria-current={isOn ? "true" : undefined} onclick={() => choose(one.kind, one.name, true)}>
              <span class="title">{labelOf(one.kind, one)}</span>
              <span class="last">{one.broken ? t("No se puede leer") : KINDS.find(({ kind }) => kind === one.kind).one()}</span>
            </button>
          {/each}
          {#if contents.moreArchived}<p class="none">{t("y {n} más, en la misma carpeta", { n: contents.moreArchived })}</p>{/if}
        </details>
      {/if}
    </nav>
    {#if versionsOf}
      {#key versionsOf}
        <MemoryVersions {space} {...versionsOf} {now} {themeTick} {onAsk} {onNotice} {onOpenPath} onBack={() => ((versionsOf = null), load())} />
      {/key}
    {:else if current && listed}
      <section>
        <header>
          <button class="back" aria-label={t("Volver a la lista")} title={t("Volver a la lista")} onclick={back}><Icon name="chevronLeft" size={14} /></button>
          <div class="heading">
            <b>{labelOf(current.kind, listed)}</b>
            <span class="status">{current.archived ? t("Archivado") : t("Cambió {when}", { when: relativeTime(listed.at, now) })}</span>
          </div>
          {#if ["topic", "plan"].includes(current.kind) && !current.archived}
            <button class="action" title={t("Versiones anteriores")} aria-label={t("Versiones anteriores")} onclick={() => showVersions(current.kind, current.name)}><Icon name="versions" size={14} /></button>
          {/if}
          {#if current.kind !== "conversation"}
            {@const label = current.archived ? t("Restaurar") : t("Archivar: los agentes no lo leen al empezar")}
            <button class="action" title={label} aria-label={label} disabled={isChanging} onclick={() => archive(current)}><Icon name={current.archived ? "archiveRestore" : "archive"} size={14} /></button>
          {/if}
          <button class="action" title={t("Eliminar")} aria-label={t("Eliminar")} disabled={isChanging} onclick={() => remove(current)}><Icon name="trash" size={14} /></button>
          {#if current.kind === "topic" && !current.archived && page?.path}
            {#each projects.filter((one) => one.place === "repo") as project (project.root)}
              {@const label = t("Pasar a {folder}", { folder: `${project.root.split("/").pop()}/${project.folder}` })}
              <button class="action" title={label} aria-label={label} onclick={() => onMoveTopic(current.name, project)}><Icon name="folder" size={14} /></button>
            {/each}
          {/if}
          {#if page?.path && !current.archived && (current.kind !== "topic" || canEdit || !page.data.isNote)}
            {@const label = current.kind === "topic" && page.data.isNote ? t("Abrir como nota") : t("Abrir el archivo")}
            <button class="action" title={label} aria-label={label} onclick={() => onOpen(page.path, current.kind)}><Icon name="pencil" size={14} /><span class="action-text">{label}</span></button>
          {/if}
        </header>
        <!-- Another thing starts at its top; the same one, read again, stays where the user was. -->
        {#key currentKey}
          <div class="content">
            {#if page}
              <MemoryPage {page} progress={current.kind === "task" ? progressOf(listed) : null} {canEdit} {themeTick} {pictureOf} onAsset={noteHint} {onOpenPath} {onNotice} />
            {:else}
              <p class="none">{t("Cargando…")}</p>
            {/if}
          </div>
        {/key}
      </section>
    {/if}
  {/if}
</div>

<style>
  .memory { position: absolute; inset: 0; display: flex; container: memory / inline-size; background: var(--bg-card); color: var(--fg); font-size: 12px; outline: none; }
  nav { width: 250px; flex-shrink: 0; box-sizing: border-box; padding: 6px; border-right: 1px solid var(--line); overflow-y: auto; }
  h3 { margin: 12px 8px 0; font-size: 0.9em; font-weight: 600; color: var(--fg-muted); }
  h3 span { font-weight: 400; }
  .about { margin: 0 8px 4px; color: var(--fg-muted); font-size: 0.85em; }
  button { border: 0; background: none; color: inherit; font: inherit; cursor: pointer; }
  button:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
  .own { display: flex; align-items: center; }
  .deleted { display: flex; align-items: center; gap: 6px; margin: 4px 0; padding: 2px 2px 2px 8px; border-radius: 6px; background: var(--bg-raised); overflow-wrap: anywhere; }
  .deleted span { flex: 1; }
  .archived { margin-top: 12px; }
  summary { padding: 4px 8px; color: var(--fg-muted); cursor: pointer; }
  summary:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
  .instructions, .entry { display: flex; box-sizing: border-box; width: 100%; padding: 6px 8px; border-radius: 6px; text-align: left; }
  .instructions { align-items: center; gap: 6px; color: var(--fg-muted); }
  .entry { flex-direction: column; align-items: stretch; gap: 1px; }
  .instructions:hover, .entry:hover { background: var(--bg-hover); color: var(--fg); }
  .entry.selected { background: var(--bg-raised); }
  .title-row { display: flex; align-items: baseline; gap: 6px; min-width: 0; }
  .title { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .title.done { color: var(--fg-muted); }
  time { flex-shrink: 0; color: var(--fg-muted); font-size: 0.85em; }
  .last { overflow: hidden; color: var(--fg-muted); font-size: 0.9em; text-overflow: ellipsis; white-space: nowrap; }
  .broken .last, .error { color: var(--danger); }
  .none { margin: 4px 8px; color: var(--fg-muted); }
  .empty { margin: auto; padding: 16px; color: var(--fg-muted); text-align: center; }
  .error { margin: 4px 8px; }
  section { display: flex; flex: 1; flex-direction: column; min-width: 0; }
  header { display: flex; align-items: center; gap: 8px; padding: 8px 14px; border-bottom: 1px solid var(--line); white-space: nowrap; }
  .heading { display: flex; flex: 1; flex-direction: column; gap: 1px; min-width: 0; }
  .heading b, .status { overflow: hidden; text-overflow: ellipsis; }
  .status { color: var(--fg-muted); font-size: 0.9em; }
  .action { display: inline-flex; align-items: center; gap: 5px; padding: 4px 7px; border-radius: 6px; color: var(--fg-muted); }
  .action:disabled { opacity: 0.5; cursor: default; }
  .action:hover { background: var(--bg-hover); color: var(--fg); }
  .back { display: none; padding: 2px; }
  .content { flex: 1; min-height: 0; padding: 12px 14px; overflow-y: auto; font-size: 13px; }
  @container memory (max-width: 560px) {
    nav { display: none; }
    .back { display: flex; }
    .is-listing nav, .memory.is-listing > nav { display: block; flex: 1; width: auto; border: 0; }
    .is-listing section { display: none; }
    header { padding: 8px 10px; }
    .action-text { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  }
  @media (pointer: coarse) {
    .instructions, .entry, .action, .back { min-height: 40px; }
    .entry { justify-content: center; }
    .action, .back { min-width: 40px; align-items: center; justify-content: center; }
  }
</style>
