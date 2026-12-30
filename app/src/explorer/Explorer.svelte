<script>
  import { listRowHeight } from "@/lib/viewport.js";
  import { hasFeature } from "@/lib/platform.js";
  import { onDestroy, tick, untrack } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import { listen } from "@/lib/ipc.js";
  import { onSshConnected } from "@/remote/status.js";
  import { writeText } from "@/lib/clipboard.js";
  import { iconUrl } from "@/icons/icons.js";
  import { collapse, expand, flatten, formatSearchHits, MAX_COMPACT, parentOf, prune, relativeTo, singleChildDir } from "@/explorer/tree.js";
  import Confirm from "@/lib/Confirm.svelte";
  import MarksBar from "@/control/MarksBar.svelte";
  import { MARK_COLORS } from "@/control/marks.js";
  import Icon from "@/lib/Icon.svelte";
  import { excludeMatcher } from "@/lib/settings.js";
  import { fitMenu } from "@/lib/menuPosition.js";
  import { t } from "@/lib/i18n.js";

  const ROW_HEIGHT = listRowHeight(26);
  const OVERSCAN = 10;

  let { root, remoteHost = null, initialExpanded = [], onExpandedChange = () => {}, onOpen = () => {}, onOpenTerminal = () => {}, onNotice = () => {}, iconsReady = false, decorations = null, marks = [], onUnmark = () => {}, showHidden = true, exclude = [], compact = true } = $props();
  const markByPath = $derived(new Map(marks.map((m) => [m.path, m])));

  let expanded = $state(new Set(initialExpanded));
  let listings = new Map();
  let version = $state(0);
  let selected = $state(null);
  let scrollTop = $state(0);
  let viewHeight = $state(400);
  let menu = $state(null);
  let editing = $state(null);
  const NEW_NOTE_NAME = t("sin-titulo.carpi");
  const PLACEHOLDER = { folder: t("carpeta (a/b)"), file: t("archivo (a/b.txt)"), note: t("nota (ideas.carpi)") };
  let confirm = $state(null);
  let host;
  let searchQuery = $state("");
  let searchRawHits = $state.raw([]);
  let searching = $state(false);
  let searchIndex = $state(0);
  let searchTimer = null;
  let searchGen = 0;

  const isVisible = $derived.by(() => {
    const excluded = excludeMatcher(exclude);
    return (e) => (showHidden || !e.name.startsWith(".")) && !excluded(e.name);
  });
  const filtering = $derived(searchQuery.trim().length > 0);
  const searchRows = $derived(filtering ? formatSearchHits(searchRawHits, isVisible) : []);
  const rows = $derived.by(() => {
    void version;
    return flatten(root, expanded, listings, isVisible, compact);
  });
  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN));
  const end = $derived(Math.min(rows.length, Math.ceil((scrollTop + viewHeight) / ROW_HEIGHT) + OVERSCAN));
  const editRowIndex = $derived(editing?.mode === "rename" ? rows.findIndex((r) => r.path === editing.path) : -1);

  async function load(dir) {
    try {
      const listing = await invoke("fs_list", { path: dir, host: remoteHost });
      listings.set(dir, listing);
      if (listing.truncated) onNotice(t("{dir}: se muestran solo los primeros 5000 elementos", { dir: relativeTo(root, dir) }));
    } catch (e) {
      listings.set(dir, { entries: [], truncated: false });
      if (dir === root) onNotice(t("No se pudo abrir {dir}: {error}", { dir, error: e }));
    }
    version++;
  }

  function syncWatch() {
    invoke("fs_watch", { dirs: [root, ...expanded], host: remoteHost });
    onExpandedChange([...expanded]);
  }

  async function toggle(row) {
    if (expanded.has(row.path)) {
      expanded = collapse(expanded, row.path);
      prune(listings, root, expanded);
      version++;
    } else {
      await expandChain(row.path);
    }
    syncWatch();
  }

  /** Expands a folder and, with compact folders on, every folder below it that is its parent's only entry. */
  async function expandChain(path) {
    expanded = expand(expanded, path);
    await load(path);
    for (let dir = path, i = 0; compact && i < MAX_COMPACT; i++) {
      const only = singleChildDir(listings.get(dir), isVisible);
      if (!only) break;
      expanded = expand(expanded, only.path);
      await load(only.path);
      dir = only.path;
    }
  }

  function activate(row) {
    selected = row.path;
    if (row.is_dir) toggle(row);
    else onOpen(row.path);
  }

  async function reloadAll() {
    listings.clear();
    await load(root);
    await Promise.all([...expanded].map((dir) => load(dir)));
  }

  // Props are getters over the parent's state; a derived stops re-runs when the path is unchanged.
  const rootDir = $derived(root);
  const activeHost = $derived(remoteHost);

  $effect(() => {
    const dir = rootDir;
    void activeHost;
    untrack(() => {
      listings = new Map();
      expanded = new Set(initialExpanded.filter((p) => p.startsWith(dir + "/")));
      clearSearch();
      reloadAll().then(syncWatch);
    });
  });

  function scheduleSearch() {
    clearTimeout(searchTimer);
    const q = searchQuery.trim();
    if (!q) {
      searchGen++;
      searchRawHits = [];
      searching = false;
      searchIndex = 0;
      restoreTree(false);
      return;
    }
    searchTimer = setTimeout(async () => {
      const gen = ++searchGen;
      searching = true;
      try {
        const res = await invoke("index_search", { root, query: q, host: remoteHost });
        if (gen !== searchGen) return;
        searchRawHits = res?.hits ?? [];
        searchIndex = 0;
      } catch {
        if (gen === searchGen) searchRawHits = [];
      } finally {
        if (gen === searchGen) searching = false;
      }
    }, 120);
  }

  function clearSearch(focus = false) {
    const wasFiltering = filtering;
    clearTimeout(searchTimer);
    searchGen++;
    searchQuery = "";
    searchRawHits = [];
    searching = false;
    searchIndex = 0;
    if (wasFiltering || focus) restoreTree(focus);
  }

  // The tree is unmounted while results show; its remounted element starts at scrollTop 0 while
  // `scrollTop` still holds the old offset, so the virtual window would render off-screen rows.
  async function restoreTree(focus) {
    await tick();
    if (!host) return;
    host.scrollTop = scrollTop;
    scrollTop = host.scrollTop;
    if (focus) host.focus();
  }

  function onSearchKeyDown(e) {
    if (e.key === "Escape") {
      e.preventDefault();
      clearSearch(true);
    } else if (e.key === "ArrowDown" && searchRows.length) {
      e.preventDefault();
      searchIndex = (searchIndex + 1) % searchRows.length;
    } else if (e.key === "ArrowUp" && searchRows.length) {
      e.preventDefault();
      searchIndex = (searchIndex - 1 + searchRows.length) % searchRows.length;
    } else if (e.key === "Enter" && searchRows[searchIndex]) {
      e.preventDefault();
      const hit = searchRows[searchIndex];
      selected = hit.path;
      onOpen(hit.path);
    }
  }

  const stopWatch = listen("fs-changed", (event) => {
    const dir = event.payload;
    if (listings.has(dir)) load(dir);
  });
  // A space restored before its host finished connecting loads as soon as it does.
  $effect(() => onSshConnected(remoteHost, () => untrack(() => reloadAll().then(syncWatch))));
  onDestroy(() => {
    clearTimeout(searchTimer);
    stopWatch.then((un) => un());
    invoke("fs_watch", { dirs: [], host: remoteHost });
  });

  function openMenu(e, row) {
    e.preventDefault();
    selected = row?.path ?? null;
    menu = { x: e.clientX, y: e.clientY, row };
  }

  const targetDir = (row) => (!row ? root : row.is_dir ? row.path : parentOf(row.path));

  function startCreate(row, dir) {
    const parent = targetDir(row);
    if (parent !== root && !expanded.has(parent)) {
      expanded = expand(expanded, parent);
      load(parent).then(syncWatch);
    }
    editing = { mode: dir === "note" ? "note" : dir ? "folder" : "file", parent, value: dir === "note" ? NEW_NOTE_NAME : "" };
    menu = null;
  }

  function startRename(row) {
    editing = { mode: "rename", path: row.path, value: row.baseName ?? row.name };
    menu = null;
  }

  async function commitEdit() {
    const edit = editing;
    editing = null;
    if (!edit || !edit.value.trim()) return;
    try {
      if (edit.mode === "rename") {
        if (edit.value !== edit.path.split("/").pop()) selected = await invoke("fs_rename", { path: edit.path, newName: edit.value.trim(), host: remoteHost });
        await load(parentOf(edit.path));
      } else {
        const name = edit.value.trim();
        const created = edit.mode === "note"
          ? await invoke("note_create", { path: `${edit.parent}/${/\.(carpi|capynote)$/i.test(name) ? name : `${name}.carpi`}`, host: remoteHost })
          : await invoke("fs_create", { parent: edit.parent, relative: name, dir: edit.mode === "folder", host: remoteHost });
        selected = created;
        await load(edit.parent);
        if (edit.mode !== "folder") onOpen(created);
      }
    } catch (e) {
      onNotice(String(e));
    }
  }

  function askTrash(row) {
    menu = null;
    confirm = {
      message: t("¿Mover «{name}» a la papelera?", { name: row.name }),
      action: t("Mover a la papelera"),
      run: async () => {
        try {
          await invoke("fs_trash", { path: row.path, host: remoteHost });
          await load(parentOf(row.path));
        } catch (e) {
          onNotice(String(e));
        }
      },
    };
  }

  function copy(text) {
    menu = null;
    writeText(text);
  }

  function onKeyDown(e) {
    if (editing || confirm) return;
    const index = rows.findIndex((r) => r.path === selected);
    const row = rows[index];
    const move = (to) => {
      e.preventDefault();
      const next = rows[Math.max(0, Math.min(rows.length - 1, to))];
      if (!next) return;
      selected = next.path;
      const top = rows.indexOf(next) * ROW_HEIGHT;
      if (top < host.scrollTop) host.scrollTop = top;
      else if (top + ROW_HEIGHT > host.scrollTop + viewHeight) host.scrollTop = top + ROW_HEIGHT - viewHeight;
    };
    if (e.key === "ArrowDown") return move(index + 1);
    if (e.key === "ArrowUp") return move(index < 0 ? 0 : index - 1);
    if (!row) return;
    if (e.key === "ArrowRight" && row.is_dir && !row.expanded) { e.preventDefault(); return toggle(row); }
    if (e.key === "ArrowLeft") {
      e.preventDefault();
      if (row.is_dir && row.expanded) return toggle(row);
      return move(rows.findIndex((r) => r.path === row.parent));
    }
    if (e.key === "Enter") { e.preventDefault(); return activate(row); }
    if (e.key === "F2") { e.preventDefault(); return startRename(row); }
    if (e.key === "Delete") { e.preventDefault(); return askTrash(row); }
  }

  function autofocus(node) {
    node.focus();
    const dot = node.value.lastIndexOf(".");
    node.setSelectionRange(0, dot > 0 ? dot : node.value.length);
  }

  function editKey(e) {
    if (e.key === "Enter") { e.preventDefault(); commitEdit(); }
    if (e.key === "Escape") { e.preventDefault(); editing = null; }
    e.stopPropagation();
  }

  export function reveal(path) {
    selected = path;
  }

  /** Starts naming a new note in the space's root folder (palette «Nueva nota»). */
  export function newNote() {
    startCreate(null, "note");
  }

  export function newFile() {
    startCreate(rows.find((r) => r.path === selected) ?? null, false);
  }

  export function collapseAll() {
    expanded = new Set();
    prune(listings, root, expanded);
    version++;
    syncWatch();
  }
</script>

<svelte:window onmousedown={() => (menu = null)} />

{#snippet markOf(path)}
  {@const mark = markByPath.get(path)}
  {#if mark}<span class="mark-dot" style="background:{MARK_COLORS[mark.color]}" title={mark.note}></span>{/if}
{/snippet}

<div class="wrap">
  <div class="filter-bar">
    <Icon name="search" size={13} />
    <input
      class="filter-input"
      bind:value={searchQuery}
      oninput={scheduleSearch}
      onkeydown={onSearchKeyDown}
      placeholder={t("Buscar archivo…")}
      spellcheck="false"
    />
    {#if searchQuery}
      <button type="button" class="filter-clear" title={t("Limpiar búsqueda")} onclick={() => clearSearch()}><Icon name="close" size={12} /></button>
    {/if}
  </div>
  {#if marks.length}
    <MarksBar {marks} {onOpen} onRemove={(path) => onUnmark([path])} onClear={() => onUnmark(marks.map((m) => m.path))} />
  {/if}

  {#if filtering}
    <div class="explorer results" role="listbox">
      {#each searchRows as row, i (row.path)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div
          class="hit"
          class:selected={i === searchIndex || row.path === selected}
          role="option"
          tabindex="-1"
          aria-selected={i === searchIndex || row.path === selected}
          onclick={() => { selected = row.path; searchIndex = i; onOpen(row.path); }}
          oncontextmenu={(e) => { e.stopPropagation(); openMenu(e, row); }}
          draggable="true"
          ondragstart={(e) => e.dataTransfer?.setData("text/x-capy-path", row.path)}
          title={row.path}
        >
          {#if iconsReady}<img class="icon" src={iconUrl(row.name)} alt="" width="16" height="16" loading="lazy" />{/if}
          <span class="name" style={decorations?.(row.path) ? `color:${decorations(row.path)}` : ""}>{row.name}</span>
          {@render markOf(row.path)}
          {#if row.dir}<span class="hit-dir">{row.dir}</span>{/if}
        </div>
      {:else}
        <div class="empty">{searching ? t("Cargando…") : t("Sin resultados")}</div>
      {/each}
    </div>
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_static_element_interactions -->
    <div
      class="explorer"
      tabindex="0"
      role="tree"
      bind:this={host}
      bind:clientHeight={viewHeight}
      onscroll={() => (scrollTop = host.scrollTop)}
      onkeydown={onKeyDown}
      oncontextmenu={(e) => openMenu(e, null)}
    >
      {#if editing && editing.mode !== "rename" && editing.parent === root}
        <div class="row editing" style="padding-left:8px">
          <span class="icon"></span>
          <input class="edit" bind:value={editing.value} use:autofocus onkeydown={editKey} onblur={commitEdit} placeholder={PLACEHOLDER[editing.mode]} />
        </div>
      {/if}
      <div class="spacer" style="height:{rows.length * ROW_HEIGHT}px">
        {#each rows.slice(start, end) as row, i (row.path)}
          {@const index = start + i}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <div
            class="row"
            class:selected={row.path === selected}
            role="treeitem"
            aria-selected={row.path === selected}
            aria-expanded={row.is_dir ? row.expanded : undefined}
            style="top:{index * ROW_HEIGHT}px;padding-left:{10 + row.depth * 14}px"
            onclick={() => activate(row)}
            oncontextmenu={(e) => { e.stopPropagation(); openMenu(e, row); }}
            draggable={!row.is_dir}
            ondragstart={(e) => e.dataTransfer?.setData("text/x-capy-path", row.path)}
            title={row.path}
          >
            <span class="chevron" class:open={row.expanded}>{#if row.is_dir}<Icon name="chevronRight" size={12} />{/if}</span>
            {#if iconsReady}<img class="icon" src={iconUrl(row.baseName, { dir: row.is_dir, expanded: row.expanded })} alt="" width="16" height="16" loading="lazy" />{/if}
            {#if editRowIndex === index}
              <input class="edit" bind:value={editing.value} use:autofocus onkeydown={editKey} onblur={commitEdit} onclick={(e) => e.stopPropagation()} />
            {:else}
              <span class="name" class:link={row.is_symlink} style={decorations?.(row.path) ? `color:${decorations(row.path)}` : ""}>{row.name}</span>
              {@render markOf(row.path)}
            {/if}
          </div>
          {#if editing && editing.mode !== "rename" && editing.parent === row.path && row.expanded}
            <div class="row editing" style="top:{(index + 1) * ROW_HEIGHT}px;padding-left:{24 + row.depth * 14}px;z-index:1">
              <input class="edit" bind:value={editing.value} use:autofocus onkeydown={editKey} onblur={commitEdit} placeholder={PLACEHOLDER[editing.mode]} />
            </div>
          {/if}
        {/each}
      </div>
      {#if rows.length === 0 && listings.has(root)}
        <div class="empty">{t("Carpeta vacía")}</div>
      {/if}
    </div>
  {/if}
</div>

{#if menu}
  {@const row = menu.row}
  <div class="menu" use:fitMenu={menu} role="menu" tabindex="-1" onmousedown={(e) => e.stopPropagation()}>
    <button onclick={() => startCreate(row, false)}>{t("Nuevo archivo…")}</button>
    <button onclick={() => startCreate(row, true)}>{t("Nueva carpeta…")}</button>
    {#if hasFeature("notes")}<button onclick={() => startCreate(row, "note")}>{t("Nueva nota…")}</button>{/if}
    <hr />
    <button onclick={() => { menu = null; onOpenTerminal(targetDir(row)); }}>{t("Abrir terminal aquí")}</button>
    {#if row}
      <button onclick={() => copy(row.path)}>{t("Copiar ruta")}</button>
      <button onclick={() => copy(relativeTo(root, row.path))}>{t("Copiar ruta relativa")}</button>
      <hr />
      <button onclick={() => startRename(row)}>{t("Renombrar")} <kbd>F2</kbd></button>
      <button class="danger" onclick={() => askTrash(row)}>{t("Mover a la papelera")} <kbd>{t("Supr")}</kbd></button>
    {/if}
  </div>
{/if}

{#if confirm}
  <Confirm message={confirm.message} action={confirm.action} onConfirm={() => { const c = confirm; confirm = null; c.run(); }} onCancel={() => (confirm = null)} />
{/if}

<style>
  .mark-dot { width: 7px; height: 7px; border-radius: 50%; flex-shrink: 0; margin-left: 6px; }
  .wrap { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .filter-bar { display: flex; align-items: center; gap: 6px; margin: 0 8px 6px; padding: 0 8px; height: 26px; flex-shrink: 0; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); color: var(--fg-faint); }
  .filter-bar:focus-within { border-color: var(--accent); color: var(--fg-muted); }
  .filter-input { flex: 1; min-width: 0; height: 100%; background: none; border: 0; outline: none; color: var(--fg); font: inherit; font-size: 12px; padding: 0; }
  .filter-input::placeholder { color: var(--fg-faint); }
  .filter-clear { width: 18px; height: 18px; display: grid; place-items: center; background: none; border: 0; border-radius: var(--radius-chip); color: var(--fg-muted); cursor: pointer; padding: 0; flex-shrink: 0; }
  .filter-clear:hover { background: var(--bg-hover); color: var(--fg); }
  .explorer { position: relative; flex: 1; min-height: 0; overflow: auto; outline: none; }
  .results { padding: 0 6px; }
  .hit { height: var(--list-row, 26px); min-width: 100%; width: max-content; display: flex; align-items: center; gap: 6px; padding: 0 10px 0 8px; border-radius: var(--radius-ctl); cursor: pointer; white-space: nowrap; box-sizing: border-box; }
  .hit:hover { background: var(--bg-hover); }
  .hit.selected { background: var(--bg-selected); }
  .hit-dir { color: var(--fg-muted); font-size: 11px; margin-left: 2px; }
  .spacer { position: relative; min-width: 100%; }
  .row { position: absolute; left: 6px; min-width: calc(100% - 12px); width: max-content; height: var(--list-row, 26px); display: flex; align-items: center; gap: 6px; padding-right: 12px; border-radius: var(--radius-ctl); cursor: pointer; white-space: nowrap; box-sizing: border-box; }
  .row.editing { position: relative; background: var(--bg-card); }
  .spacer .row.editing { position: absolute; }
  .row:hover { background: var(--bg-hover); }
  .row.selected { background: var(--bg-selected); }
  .explorer:focus .row.selected { box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 60%, transparent); }
  .chevron { width: 12px; height: 12px; flex-shrink: 0; color: var(--fg-faint); transition: transform var(--ease); }
  .chevron.open { transform: rotate(90deg); }
  .icon { width: 16px; height: 16px; flex-shrink: 0; }
  .name { white-space: nowrap; }
  .name.link { font-style: italic; }
  .edit { flex: 1; min-width: 140px; height: 22px; background: var(--bg-raised); border: 1px solid var(--accent); border-radius: var(--radius-chip); color: var(--fg); font: inherit; padding: 0 6px; outline: none; }
  .empty { padding: 12px; color: var(--fg-muted); }
  .menu { position: fixed; z-index: 60; min-width: 210px; padding: 4px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); box-shadow: var(--shadow-pop); display: flex; flex-direction: column; }
  .menu button { display: flex; align-items: center; justify-content: space-between; gap: 16px; height: 28px; text-align: left; background: none; border: 0; border-radius: var(--radius-chip); padding: 0 10px; color: var(--fg); font: inherit; cursor: pointer; }
  .menu button:hover { background: var(--bg-hover); }
  .menu .danger { color: var(--danger); }
  .menu hr { border: 0; border-top: 1px solid var(--line); margin: 4px 6px; }
  kbd { font-family: var(--font-mono); font-size: 11px; opacity: 0.7; }
</style>
