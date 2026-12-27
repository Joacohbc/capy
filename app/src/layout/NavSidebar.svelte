<script>
  import { hasFeature } from "@/lib/platform.js";
  import { onDestroy } from "svelte";
  import logo from "@assets/capy.svg?url";
  import testingLogo from "@assets/capy-testing.svg?url";
  import Icon from "@/lib/Icon.svelte";
  import SpaceBadge from "@/layout/SpaceBadge.svelte";
  import { fitMenu } from "@/lib/menuPosition.js";
  import { t } from "@/lib/i18n.js";

  let {
    width,
    rail = false,
    // Drawn as a drawer over the panel (capy-web on a phone): the rail button closes it.
    compact = false,
    testing = false,
    spaces,
    activeSpace,
    agentsOf = () => [],
    sections = [],
    sectionState = {},
    onSectionChange = () => {},
    body,
    onSelect,
    onCreate,
    onCreateSsh = () => {},
    sshStatuses = {},
    onChangeFolder,
    onRename,
    onClose,
    onMove,
    onStep = () => {},
    onArchive = () => {},
    onPickIcon = () => {},
    onPalette,
    onHide,
    onSettings,
    onResize = () => {},
    onRail = () => {},
    spacesHeight = null,
    onSpacesResize = () => {},
  } = $props();

  let liveHeights = $state({});

  function startBodyResize(e, key) {
    e.preventDefault();
    const bodyEl = e.currentTarget.previousElementSibling;
    if (!bodyEl) return;
    const startY = e.clientY;
    const startHeight = bodyEl.getBoundingClientRect().height;
    const move = (ev) => (liveHeights = { ...liveHeights, [key]: Math.min(900, Math.max(30, startHeight + ev.clientY - startY)) });
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      document.body.classList.remove("dragging-column");
      const height = liveHeights[key];
      const { [key]: _, ...rest } = liveHeights;
      liveHeights = rest;
      if (height != null) onSectionChange(key, { height: Math.round(height) });
    };
    document.body.classList.add("dragging-column");
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  }

  const isOpen = (key) => sectionState[key]?.open ?? true;
  const heightOf = (key) => liveHeights[key] ?? sectionState[key]?.height ?? null;

  const MIN_WIDTH = 160;
  const MAX_WIDTH = 480;
  const RAIL_WIDTH = 62;
  const RAIL_BELOW = 110;
  let liveWidth = $state(null);
  let liveRail = $state(null);
  const railShown = $derived(liveRail ?? rail);

  let liveSpaces = $state(null);
  const SPACES_MIN = 64;
  // A collapsed or squeezed section still shows its header row (row height + block padding).
  const BLOCK_MIN = 36;
  const sectionsMin = $derived(sections.length * BLOCK_MIN);
  let spacesHost;

  function startSectionDrag(e) {
    e.preventDefault();
    const startY = e.clientY;
    const startHeight = spacesHost.getBoundingClientRect().height;
    // Keep every section header on screen: the spaces list may only take what the sections leave free.
    const nav = spacesHost.parentElement;
    const footer = nav.querySelector("footer")?.offsetHeight ?? 0;
    const limit = Math.max(SPACES_MIN, nav.clientHeight - spacesHost.offsetTop - footer - sectionsMin - 8);
    const move = (ev) => (liveSpaces = Math.min(limit, Math.max(SPACES_MIN, startHeight + ev.clientY - startY)));
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      document.body.classList.remove("dragging-column");
      if (liveSpaces !== null) onSpacesResize(Math.round(liveSpaces));
      liveSpaces = null;
    };
    document.body.classList.add("dragging-column");
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  }

  // Dragging below RAIL_BELOW collapses to the icon rail; dragging the rail out expands it again.
  function startDrag(e) {
    e.preventDefault();
    const startX = e.clientX;
    const startWidth = rail ? RAIL_WIDTH : width;
    const move = (ev) => {
      const raw = startWidth + ev.clientX - startX;
      liveRail = raw < RAIL_BELOW;
      liveWidth = Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, raw));
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      document.body.classList.remove("dragging-row");
      if (liveRail !== null) {
        if (liveRail) onRail(true);
        else onResize(liveWidth, false);
      }
      liveWidth = liveRail = null;
    };
    document.body.classList.add("dragging-row");
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  }

  let menu = $state(null);
  let renaming = $state(null);
  let dragSpace = $state(null);
  let dragGhost = $state(null);
  let dropMark = $state(null);
  let railSpacesHost;
  let archivedOpen = $state(false);
  let suppressClick = false;
  let cancelDrag = null;

  onDestroy(() => cancelDrag?.());

  const SPACE_DRAG_THRESHOLD_PX = 6;

  const shown = $derived(spaces.filter((s) => !s.archived));
  const archived = $derived(spaces.filter((s) => s.archived));

  const home = (path) => path.replace(/^\/home\/[^/]+/, "~");

  function openMenu(e, space) {
    e.preventDefault();
    menu = { x: e.clientX, y: e.clientY, space };
  }

  function commitRename() {
    const name = renaming?.value.trim();
    if (name) onRename(renaming.id, name);
    renaming = null;
  }

  /** Final visible index and Y offset inside `container` for dropping the dragged space. */
  function spaceDropAt(container, clientX, clientY, dragId) {
    if (!container) return null;
    const rect = container.getBoundingClientRect();
    if (clientX < rect.left - 16 || clientX > rect.right + 16 || clientY < rect.top - 12 || clientY > rect.bottom + 12) return null;
    const others = [...container.querySelectorAll("[data-drop-space]")]
      .filter((el) => el.dataset.dropSpace !== dragId)
      .map((el) => ({ id: el.dataset.dropSpace, rect: el.getBoundingClientRect() }));
    if (!others.length) return null;
    const shownIndex = others.filter((o) => o.rect.top + o.rect.height / 2 < clientY).length;
    const edgeY = shownIndex <= 0 ? others[0].rect.top : shownIndex >= others.length ? others[others.length - 1].rect.bottom : others[shownIndex].rect.top;
    const y = edgeY - rect.top + container.scrollTop;
    return { shownIndex, others, y: Math.max(2, y) };
  }

  /** Drags a space vertically to reorder it; works in both the full list and the compact rail. */
  function startSpaceDrag(e, space, inRail = false) {
    if (e.button !== 0 || e.target.closest?.(".badge-pick, .space-steps, input, select, textarea, a, [contenteditable='true']")) return;
    const spaceId = space.id;
    const rowRect = e.currentTarget.getBoundingClientRect();
    const offsetX = Math.max(8, Math.min(e.clientX - rowRect.left, 160));
    const offsetY = Math.max(6, Math.min(e.clientY - rowRect.top, 20));
    const x0 = e.clientX;
    const y0 = e.clientY;
    let dragging = false;
    const move = (ev) => {
      if (!dragging) {
        if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < SPACE_DRAG_THRESHOLD_PX) return;
        dragging = true;
        dragSpace = spaceId;
        document.body.classList.add("dragging-space");
      }
      ev.preventDefault();
      dragGhost = { space, x: ev.clientX - offsetX, y: ev.clientY - offsetY };
      dropMark = spaceDropAt(inRail ? railSpacesHost : spacesHost, ev.clientX, ev.clientY, spaceId);
    };
    const finish = (commit) => {
      cancelDrag = null;
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", onUp);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("keydown", onKey);
      document.body.classList.remove("dragging-space");
      const target = dropMark;
      dragSpace = null;
      dragGhost = null;
      dropMark = null;
      if (dragging) {
        suppressClick = true;
        setTimeout(() => { suppressClick = false; }, 0);
      }
      if (!commit || !dragging || !target) return;
      const fromShown = shown.findIndex((s) => s.id === spaceId);
      if (target.shownIndex === fromShown) return;
      const withoutDragged = spaces.filter((s) => s.id !== spaceId);
      const lastIdx = target.shownIndex >= target.others.length
        ? withoutDragged.findIndex((s) => s.id === target.others[target.others.length - 1].id)
        : -1;
      const toIndex = target.shownIndex >= target.others.length
        ? (lastIdx >= 0 ? lastIdx + 1 : -1)
        : withoutDragged.findIndex((s) => s.id === target.others[target.shownIndex].id);
      if (toIndex >= 0) onMove(spaceId, toIndex);
    };
    const onUp = () => finish(true);
    const onBlur = () => finish(false);
    const onKey = (ev) => { if (ev.key === "Escape") { ev.preventDefault(); finish(false); } };
    cancelDrag = () => finish(false);
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", onUp);
    window.addEventListener("blur", onBlur);
    window.addEventListener("keydown", onKey);
  }

  function act(fn) {
    fn(menu.space);
    menu = null;
  }
</script>

<svelte:window onclick={() => (menu = null)} />

{#if railShown}
<aside class="nav rail" style="width:{RAIL_WIDTH}px">
  <div class="rail-top">
    <button title={t("Expandir barra")} onclick={() => onRail(false)}><Icon name="panel" size={15} /></button>
    <button title={t("Paleta de comandos (Ctrl+Shift+P)")} onclick={onPalette}><Icon name="search" size={15} /></button>
    <button title={t("Nuevo espacio desde carpeta (Ctrl+Shift+N)")} onclick={onCreate}><Icon name="plus" size={15} /></button>
  </div>
  <div class="rail-spaces" class:dropping={!!dragSpace} bind:this={railSpacesHost}>
    {#each shown as s (s.id)}
      {@const states = agentsOf(s.id)}
      <button
        class="rail-space"
        data-drop-space={s.id}
        class:active={s.id === activeSpace}
        class:dragging={dragSpace === s.id}
        title="{s.name}\n{home(s.cwd)}"
        ondragstart={(e) => e.preventDefault()}
        onmousedown={(e) => startSpaceDrag(e, s, true)}
        onclick={() => { if (!suppressClick) onSelect(s.id); }}
        oncontextmenu={(e) => openMenu(e, s)}
      >
        <SpaceBadge space={s} size={22} />
        {#if states.length}<span class="dot corner {states[0]}"></span>{/if}
      </button>
    {/each}
    {#if dropMark}<span class="space-drop rail-drop" style="top:{dropMark.y}px"></span>{/if}
  </div>
  <div class="rail-sections">
    {#each sections as section (section.key)}
      <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
      <div class="rail-block" title="{section.title} {section.badge ?? ''}" onclick={() => { onSectionChange(section.key, { open: true }); onRail(false); }}>
        {@render body(section, "rail")}
      </div>
    {/each}
  </div>
  <footer><button class="settings rail-settings" title={t("Ajustes")} onclick={onSettings}><Icon name="settings" size={15} /></button></footer>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="grip" title={t("Arrastra para expandir")} onmousedown={startDrag} ondblclick={() => onResize(240, false)}></div>
</aside>
{:else}
<aside class="nav" class:compact style="width:{liveWidth ?? width}px">
  <header class="brand" data-tauri-drag-region>
    <img src={testing ? testingLogo : logo} alt="" width="18" height="18" />
    <span class="name">capy</span>
    <button title={t("Paleta de comandos (Ctrl+Shift+P)")} onclick={onPalette}><Icon name="search" size={15} /></button>
    <button title={compact ? t("Cerrar") : t("Compactar barra (oculta con Ctrl+Shift+B)")} onclick={() => onRail(true)}><Icon name={compact ? "close" : "panel"} size={15} /></button>
  </header>

  <section class="spaces" class:dropping={!!dragSpace} bind:this={spacesHost} style={(liveSpaces ?? spacesHeight) != null ? `height:${liveSpaces ?? spacesHeight}px; max-height:none` : ""}>
    <div class="section-head">
      <span>{t("Espacios")}</span>
      <span class="head-actions">
        {#if hasFeature("ssh")}<button title={t("Conectar espacio por SSH")} onclick={onCreateSsh}><Icon name="server" size={14} /></button>{/if}
        <button title={t("Nuevo espacio desde carpeta (Ctrl+Shift+N)")} onclick={onCreate}><Icon name="plus" size={15} /></button>
      </span>
    </div>
    {#each shown as s, i (s.id)}
      {@const states = agentsOf(s.id)}
      {#if renaming?.id === s.id}
        <!-- svelte-ignore a11y_autofocus -->
        <input
          class="rename"
          bind:value={renaming.value}
          autofocus
          spellcheck="false"
          onkeydown={(e) => { if (e.key === "Enter") commitRename(); else if (e.key === "Escape") renaming = null; }}
          onblur={commitRename}
        />
      {:else}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="space"
          data-drop-space={s.id}
          class:active={s.id === activeSpace}
          class:dragging={dragSpace === s.id}
          title={s.cwd}
          ondragstart={(e) => e.preventDefault()}
          onmousedown={(e) => startSpaceDrag(e, s, false)}
          oncontextmenu={(e) => openMenu(e, s)}
        >
          <button
            type="button"
            class="space-main"
            onclick={(e) => { if (suppressClick) return; if (e.detail === 2) renaming = { id: s.id, value: s.name }; else if (e.detail <= 1) onSelect(s.id); }}
          >
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <span
              class="badge-pick"
              role="button"
              tabindex="-1"
              title={t("Elegir ícono…")}
              onclick={(e) => { e.stopPropagation(); onPickIcon(s.id); }}
            ><SpaceBadge space={s} /></span>
            <span class="label">
              <span class="title">{s.name}</span>
              <span class="path">
                {#if s.host}
                  <span class="ssh-dot {sshStatuses[s.host] ?? 'connecting'}"></span>
                  <span class="ssh-host">{s.host}</span>
                {/if}
                {home(s.cwd)}
              </span>
            </span>
            {#each states.slice(0, 4) as state}<span class="dot {state}"></span>{/each}
          </button>
          <span class="space-steps">
            {#if shown.length > 1}
              <button
                type="button"
                title={t("Mover arriba")}
                aria-label={t("Mover arriba")}
                disabled={i === 0}
                onclick={() => onStep(s.id, -1)}
              ><Icon name="up" size={12} /></button>
              <button
                type="button"
                title={t("Mover abajo")}
                aria-label={t("Mover abajo")}
                disabled={i === shown.length - 1}
                onclick={() => onStep(s.id, 1)}
              ><Icon name="down" size={12} /></button>
            {/if}
            <button
              type="button"
              title={t("Archivar espacio")}
              aria-label={t("Archivar espacio")}
              onclick={() => onArchive(s.id)}
            ><Icon name="archive" size={12} /></button>
            <button
              type="button"
              class="danger"
              title={t("Cerrar espacio")}
              aria-label={t("Cerrar espacio")}
              onclick={() => onClose(s.id)}
            ><Icon name="close" size={12} /></button>
          </span>
        </div>
      {/if}
    {/each}
    {#if archived.length}
      <button class="archived-toggle" onclick={() => (archivedOpen = !archivedOpen)}>
        <span class="chevron" class:open={archivedOpen}><Icon name="chevronRight" size={11} /></span>
        {t("Archivados ({n})", { n: archived.length })}
      </button>
      {#if archivedOpen}
        {#each archived as s (s.id)}
          <button class="space archived" title={t("Abrir y desarchivar")} onclick={() => onSelect(s.id)} oncontextmenu={(e) => openMenu(e, s)}>
            <SpaceBadge space={s} />
            <span class="label"><span class="title">{s.name}</span></span>
          </button>
        {/each}
      {/if}
    {/if}
    {#if dropMark}<span class="space-drop" style="top:{dropMark.y}px"></span>{/if}
  </section>

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="divider" title={t("Arrastra para cambiar la altura; doble clic restablece")} onmousedown={startSectionDrag} ondblclick={() => onSpacesResize(null)}></div>
  <div class="sections" style="min-height:{sectionsMin}px">
    {#each sections as section (section.key)}
      {@const open = isOpen(section.key)}
      <section class="block" class:open>
        <div class="block-head">
          <button class="toggle" onclick={() => onSectionChange(section.key, { open: !open })}>
            <span class="block-title">{section.title}</span>
            {#if section.source}<span class="block-source" class:remote={section.source.remote} title={section.source.remote ? t("Datos de {host}", { host: section.source.host }) : t("Datos de este equipo")}>{section.source.host ?? t("local")}</span>{/if}
            {#if section.badge}<span class="block-badge">{section.badge}</span>{/if}
            <span class="chevron" class:open><Icon name="chevronRight" size={11} /></span>
          </button>
          {#if open && section.actions?.length}
            <span class="block-actions">
              {#each section.actions as action}
                <button class:on={action.active} title={action.title ?? action.label} onclick={() => action.run?.()}>
                  {#if action.icon}<Icon name={action.icon} size={13} />{/if}{action.label ?? ""}
                </button>
              {/each}
            </span>
          {/if}
        </div>
        <div class="block-body" class:compact={!open} style={open && heightOf(section.key) != null ? `height:${heightOf(section.key)}px` : ""}>
          {@render body(section, open ? "full" : "compact")}
        </div>
        {#if open}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="divider" title={t("Arrastra para cambiar la altura; doble clic la ajusta al contenido")} onmousedown={(e) => startBodyResize(e, section.key)} ondblclick={() => onSectionChange(section.key, { height: null })}></div>
        {/if}
      </section>
    {/each}
  </div>

  <footer>
    <button class="settings" onclick={onSettings}><Icon name="settings" size={15} /> {t("Ajustes")}</button>
  </footer>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="grip" title={t("Arrastra para cambiar el ancho (hacia la izquierda la compacta); doble clic restablece")} onmousedown={startDrag} ondblclick={() => onResize(240, false)}></div>
</aside>
{/if}

{#if dragGhost}
  <div class="drag-ghost" style="transform:translate3d({dragGhost.x}px,{dragGhost.y}px,0) scale(1.03)">
    <SpaceBadge space={dragGhost.space} size={18} />
    <span class="ghost-label">{dragGhost.space.name}</span>
  </div>
{/if}

{#if menu}
  <div class="menu" use:fitMenu={menu} role="menu">
    <div class="head">{home(menu.space.cwd)}</div>
    <button role="menuitem" onclick={() => { onChangeFolder(menu.space.id); menu = null; }}><Icon name="folder" size={14} />{t("Cambiar carpeta…")}</button>
    <button role="menuitem" onclick={() => { renaming = { id: menu.space.id, value: menu.space.name }; menu = null; }}><Icon name="pencil" size={14} />{t("Renombrar")}</button>
    <button role="menuitem" onclick={() => { onPickIcon(menu.space.id); menu = null; }}><Icon name="sparkles" size={14} />{t("Elegir ícono…")}</button>
    {#if menu.space.archived}
      <button role="menuitem" onclick={() => act((s) => onSelect(s.id))}><Icon name="archiveRestore" size={14} />{t("Desarchivar")}</button>
    {:else}
      <button role="menuitem" onclick={() => act((s) => onArchive(s.id))}><Icon name="archive" size={14} />{t("Archivar espacio")}</button>
    {/if}
    <button role="menuitem" class="danger" onclick={() => { onClose(menu.space.id); menu = null; }}><Icon name="close" size={14} />{t("Cerrar espacio")}</button>
  </div>
{/if}

<style>
  .nav { position: relative; display: flex; flex-direction: column; flex-shrink: 0; min-height: 0; background: var(--bg-app); }
  button { background: none; border: 0; color: inherit; font: inherit; cursor: pointer; padding: 0; }
  .brand { display: flex; align-items: center; gap: 8px; height: 40px; padding: 0 8px 0 14px; flex-shrink: 0; }
  .brand .name { flex: 1; min-width: 0; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .brand button { flex-shrink: 0; }
  .brand button, .section-head > button, .head-actions button { display: grid; place-items: center; width: 26px; height: 26px; border-radius: var(--radius-ctl); color: var(--fg-muted); transition: background var(--ease), color var(--ease); }
  .brand button:hover, .section-head > button:hover, .head-actions button:hover { background: var(--bg-hover); color: var(--fg); }
  .section-head { display: flex; align-items: center; gap: 4px; justify-content: space-between; height: 28px; padding: 0 8px 0 14px; font-size: 11px; font-weight: 600; color: var(--fg-muted); }
  .section-head.toggle { justify-content: flex-start; width: 100%; padding-left: 8px; font-weight: 600; color: var(--fg); }
  .section-head.toggle:hover { background: var(--bg-hover); }
  .spaces { position: relative; display: flex; flex-direction: column; padding-bottom: 6px; overflow-y: auto; max-height: 45%; flex-shrink: 1; min-height: 64px; transition: background var(--ease); }
  .spaces.dropping, .rail-spaces.dropping { background: color-mix(in srgb, var(--accent) 6%, transparent); }
  .divider { height: 7px; margin: -3px 0; flex-shrink: 0; cursor: row-resize; position: relative; z-index: 2; background: linear-gradient(var(--line), var(--line)) center / calc(100% - 24px) 1px no-repeat; }
  .divider:hover { background: color-mix(in srgb, var(--accent) 50%, transparent); }
  .space { display: flex; align-items: center; min-height: var(--row-h); margin: 1px 8px; border: 1px solid transparent; border-radius: var(--radius-ctl); transition: background var(--ease), opacity var(--ease), transform var(--ease), border-color var(--ease); }
  .space:hover { background: var(--bg-hover); }
  .space:has(> .space-main:focus-visible), .space.archived:focus-visible { outline: none; box-shadow: inset 0 0 0 1px var(--accent); }
  .space.active { background: var(--bg-selected); }
  .space.dragging, .rail-space.dragging { opacity: 0.35; border: 1px dashed var(--accent); background: color-mix(in srgb, var(--accent) 8%, transparent); transform: scale(0.97); }
  .space-drop { position: absolute; left: 10px; right: 10px; height: 2px; margin-top: -1px; border-radius: 2px; background: var(--accent); box-shadow: 0 0 8px color-mix(in srgb, var(--accent) 65%, transparent); pointer-events: none; z-index: 5; transition: top var(--ease); }
  .space-drop::before, .space-drop::after { content: ""; position: absolute; top: 50%; width: 6px; height: 6px; border-radius: 50%; background: var(--accent); transform: translateY(-50%); }
  .space-drop::before { left: -3px; }
  .space-drop::after { right: -3px; }
  .space-drop.rail-drop { left: 6px; right: 6px; }
  :global(body.dragging-space), :global(body.dragging-space *) { cursor: grabbing !important; user-select: none; }
  .space-main { flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px; min-height: var(--row-h); padding: 4px 8px; text-align: left; outline: none; border-radius: var(--radius-ctl); }
  .space-steps { display: none; align-items: center; gap: 1px; flex-shrink: 0; padding-right: 4px; }
  .space:hover .space-steps, .space:has(:focus-visible) .space-steps { display: flex; }
  .space-steps button { display: grid; place-items: center; width: 18px; height: 18px; border-radius: var(--radius-chip); color: var(--fg-muted); transition: background var(--ease), color var(--ease); }
  .space-steps button:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  .space-steps button:focus-visible { outline: none; box-shadow: inset 0 0 0 1px var(--accent); }
  .space-steps button:disabled { opacity: 0.28; cursor: default; }
  .space-steps button.danger:hover { color: var(--danger); }
  .badge-pick { display: grid; place-items: center; flex-shrink: 0; border-radius: var(--radius-chip); cursor: pointer; }
  .badge-pick:hover { box-shadow: 0 0 0 1px var(--line-focus); }
  .label { flex: 1; min-width: 0; display: flex; flex-direction: column; line-height: 1.25; }
  .title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .path { font-family: var(--font-mono); font-size: 10px; color: var(--fg-faint); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .space:not(.active) .path { display: none; }
  .space.archived { gap: 10px; padding: 4px 8px; text-align: left; opacity: 0.6; }
  .space.archived:hover { opacity: 1; }
  .archived-toggle { display: flex; align-items: center; gap: 4px; height: 24px; margin: 4px 8px 0; padding: 0 8px; border-radius: var(--radius-ctl); font-size: 11px; color: var(--fg-muted); }
  .archived-toggle:hover { background: var(--bg-hover); color: var(--fg); }
  .dot { width: 7px; height: 7px; border-radius: 50%; flex-shrink: 0; background: var(--fg-muted); }
  .dot.working { background: var(--accent); }
  .dot.waiting { background: var(--warning); }
  .dot.done { background: var(--success, #73c991); }
  .rename { margin: 1px 8px; background: var(--bg-raised); color: var(--fg); border: 1px solid var(--accent); border-radius: var(--radius-ctl); padding: 5px 6px; font: inherit; outline: none; }
  /* Open sections give up height first (their bodies scroll), so every header stays visible. */
  .sections { flex: 1 0 auto; flex-basis: 0; display: flex; flex-direction: column; overflow-y: auto; overflow-x: hidden; }
  .block { display: flex; flex-direction: column; padding: 2px 0 6px; flex: 0 0 auto; min-height: 36px; }
  .block.open { flex-shrink: 1; }
  .block-head, .block > .divider { flex-shrink: 0; }
  .block + .block { border-top: 1px solid var(--line); }
  .block-head { display: flex; align-items: center; gap: 2px; height: var(--row-h); padding-right: 8px; }
  .toggle { flex: 1; min-width: 0; display: flex; align-items: center; gap: 5px; height: 100%; padding: 0 4px 0 14px; font-size: 11px; font-weight: 600; color: var(--fg-muted); text-align: left; transition: color var(--ease); }
  .toggle:hover { color: var(--fg); }
  
  .block-title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .block-badge { color: var(--fg-faint); font-weight: normal; font-size: 11px; white-space: nowrap; }
  .block-actions { display: flex; gap: 1px; flex-shrink: 0; }
  .block-actions button { display: inline-flex; align-items: center; gap: 3px; height: 20px; padding: 0 6px; border-radius: var(--radius-chip); font-size: 10px; font-weight: 600; color: var(--fg-muted); }
  .block-actions button:hover { background: var(--bg-hover); color: var(--fg); }
  .block-actions button.on { background: var(--bg-selected); color: var(--fg); }
  .block-body { overflow-y: auto; overflow-x: hidden; max-height: calc(var(--app-h, 100vh) * 0.6); min-height: 0; flex: 0 1 auto; }
  .block-body[style*="height"] { max-height: none; }
  .block-body.compact { max-height: none; overflow: hidden; }
  .nav { container-type: inline-size; }
  @container (max-width: 215px) { .block-actions { display: none; } }
  /* A phone has no height to share between sections: the whole drawer scrolls. */
  .nav.compact { overflow-y: auto; }
  .nav.compact .brand { position: sticky; top: 0; z-index: 6; background: var(--bg-app); }
  .nav.compact .spaces { max-height: none !important; height: auto !important; flex-shrink: 0; }
  .nav.compact .sections { flex: 0 0 auto; overflow: visible; }
  .nav.compact .block { flex-shrink: 0; }
  .rail { align-items: stretch; }
  .rail-top, .rail-spaces { display: flex; flex-direction: column; align-items: center; gap: 2px; padding: 6px 0; flex-shrink: 0; }
  .rail-top button { display: grid; place-items: center; width: 30px; height: 28px; border-radius: var(--radius-ctl); color: var(--fg-muted); }
  .rail-top button:hover { background: var(--bg-hover); color: var(--fg); }
  .rail-spaces { position: relative; border-top: 1px solid var(--line); overflow-y: auto; max-height: 40%; flex-shrink: 1; transition: background var(--ease); }
  .rail-space { position: relative; display: grid; place-items: center; width: 34px; height: 32px; border: 1px solid transparent; border-radius: var(--radius-ctl); transition: background var(--ease), opacity var(--ease), transform var(--ease), border-color var(--ease); }
  .rail-space:hover { background: var(--bg-hover); }
  .rail-space.active { background: var(--bg-selected); }
  .dot.corner { position: absolute; right: 3px; bottom: 3px; box-shadow: 0 0 0 2px var(--bg-app); }
  .rail-sections { flex: 1; min-height: 0; overflow-y: auto; overflow-x: hidden; border-top: 1px solid var(--line); }
  .rail-block { padding: 8px 6px; border-bottom: 1px solid var(--line); cursor: pointer; }
  .rail-block:hover { background: var(--bg-hover); }
  .rail-block:empty { display: none; }
  .rail-settings { justify-content: center; }
  .chevron { display: grid; place-items: center; width: 12px; color: var(--fg-faint); transition: transform var(--ease); }
  .chevron.open { transform: rotate(90deg); }
  footer { border-top: 1px solid var(--line); padding: 6px 8px; flex-shrink: 0; margin-top: auto; }
  .settings { display: flex; align-items: center; gap: 8px; width: 100%; height: var(--row-h); padding: 0 8px; border-radius: var(--radius-ctl); color: var(--fg-muted); }
  .settings:hover { background: var(--bg-hover); color: var(--fg); }
  .grip { position: absolute; top: 0; bottom: 0; right: -3px; width: 6px; cursor: col-resize; z-index: 3; }
  .grip:hover { background: color-mix(in srgb, var(--accent) 40%, transparent); }
  .menu { position: fixed; z-index: 60; min-width: 190px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); padding: 4px; display: flex; flex-direction: column; box-shadow: var(--shadow-pop); }
  .menu .head { font-size: 11px; color: var(--fg-muted); padding: 2px 8px 4px; max-width: 280px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .menu button { display: flex; align-items: center; gap: 8px; text-align: left; height: 28px; padding: 0 10px; border-radius: var(--radius-chip); color: var(--fg); }
  .menu button :global(.icon) { color: var(--fg-muted); }
  .menu button:hover { background: var(--bg-hover); }
  .menu button:hover :global(.icon) { color: inherit; }
  .menu button.danger:hover { color: var(--danger); }
  .head-actions { display: flex; align-items: center; gap: 4px; margin-right: -4px; }
  .ssh-dot { display: inline-block; width: 6px; height: 6px; border-radius: 50%; margin-right: 4px; vertical-align: middle; background: var(--fg-muted); }
  .ssh-dot.connected { background: var(--success, #73c991); }
  .ssh-dot.reconnecting { background: var(--warning); }
  .ssh-dot.auth_error, .ssh-dot.error { background: var(--danger); }
  .ssh-host { color: var(--accent); margin-right: 4px; font-weight: 600; }
  .block-source { font-family: var(--font-mono); font-size: 10px; font-weight: 600; padding: 1px 5px; border-radius: var(--radius-chip); background: var(--bg-app); color: var(--fg-faint); border: 1px solid var(--line); white-space: nowrap; }
  .block-source.remote { color: var(--accent); border-color: color-mix(in srgb, var(--accent) 45%, transparent); }
</style>
