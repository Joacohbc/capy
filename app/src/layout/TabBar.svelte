<script>
  import { onDestroy } from "svelte";
  import Icon from "@/lib/Icon.svelte";
  import PanelIcon from "@/layout/PanelIcon.svelte";
  import logo from "@assets/capy.svg?url";
  import testingLogo from "@assets/capy-testing.svg?url";
  import WindowControls from "@/layout/WindowControls.svelte";
  import { hasFeature } from "@/lib/platform.js";
  import { MAX_TAB_TITLE } from "@/layout/workspace.js";
  import { fitMenu } from "@/lib/menuPosition.js";
  import { t, tn } from "@/lib/i18n.js";

  let { tabs, activeTab, labelFor, iconOf = () => null, agentOf = () => null, onSelectTab, onCloseTab, onNewTab, launchOptions = null, agentIcon = () => null, onLaunchAgent = () => {}, onOpenSessions = null, detachedCount = 0, onRenameTab = () => {}, onRenameDone = () => {}, onMoveTab = () => {}, gitCount = 0, gitBranch = null, hasRepo = false, gitOpen = false, onToggleGit = () => {}, showLogo = true, testing = false, onShowNav = () => {}, editorMode = false, filesOpen = true, onToggleFiles = () => {}, skillsOpen = false, onToggleSkills = null, sideOpen = null, onToggleSide = () => {}, onWebServe = null, webServing = false, onWebPhone = null, compact = false } = $props();

  // The tabs scroll sideways on a phone: keep the active one in sight.
  $effect(() => {
    if (!compact || !activeTab || !tabs.length) return;
    nav?.querySelector(".tab.active")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  });

  let menu = $state(null);
  /** The "+" menu: a plain terminal, the agents used on this machine and, unfolded on demand, the rest. */
  let newMenu = $state(null);

  function openNewMenu(e) {
    if (!launchOptions || (!launchOptions.used.length && !launchOptions.more.length)) return onNewTab();
    e.stopPropagation();
    if (newMenu) { newMenu = null; return; }
    const r = e.currentTarget.getBoundingClientRect();
    newMenu = { x: r.left, y: r.bottom + 4, more: !launchOptions.used.length };
  }

  /** Keyboard: the menu takes focus on open, arrows move between items. */
  function focusFirst(node) {
    node.querySelector("button")?.focus();
  }

  function menuKeys(e) {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const items = [...e.currentTarget.querySelectorAll("button")];
    const at = items.indexOf(document.activeElement);
    items[(at + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length]?.focus();
  }

  function launch(agent) {
    newMenu = null;
    if (agent) onLaunchAgent(agent);
    else onNewTab();
  }
  let renaming = $state(null);
  let nav;
  let dragTab = $state(null);
  let dragGhost = $state(null);
  let dropMark = $state(null);
  let cancelDrag = null;

  onDestroy(() => cancelDrag?.());

  const TAB_DRAG_THRESHOLD_PX = 6;

  export function startRename(tabId) {
    const target = tabs.find((tb) => tb.id === tabId);
    if (!target) return;
    menu = null;
    const initial = target.title ?? labelFor(target).replace(/ ●$/, "");
    renaming = { id: target.id, value: initial, initial };
  }

  function focusSelect(node) {
    node.focus();
    node.select();
  }

  function commitRename(restoreFocus = false) {
    if (!renaming) return;
    const { id, value, initial } = renaming;
    renaming = null;
    const trimmed = value.trim();
    if (!trimmed) onRenameTab(id, null);
    else if (value !== initial) onRenameTab(id, trimmed);
    if (restoreFocus) onRenameDone();
  }

  function cancelRename(restoreFocus = false) {
    if (!renaming) return;
    renaming = null;
    if (restoreFocus) onRenameDone();
  }

  function openMenu(e, tab) {
    e.preventDefault();
    menu = { x: e.clientX, y: e.clientY, tab };
  }

  /** Final index and marker offset for dropping the dragged tab at `clientX` inside the tab bar. */
  function dropAt(clientX, clientY, dragId) {
    if (!nav) return null;
    const navRect = nav.getBoundingClientRect();
    if (clientY < navRect.top - 12 || clientY > navRect.bottom + 12 || clientX < navRect.left - 8 || clientX > navRect.right + 8) return null;
    const others = [...nav.querySelectorAll(".tab[data-drop-tab]")]
      .filter((el) => el.dataset.dropTab !== dragId)
      .map((el) => el.getBoundingClientRect());
    if (!others.length) return null;
    const index = others.filter((r) => r.left + r.width / 2 < clientX).length;
    const x = index <= 0 ? others[0].left : index >= others.length ? others[others.length - 1].right : others[index].left;
    return { index, x: Math.max(2, Math.min(navRect.width - 2, x - navRect.left)) };
  }

  /** Drags a tab along the bar; a short move is still a plain click. */
  function startTabDrag(e, tab) {
    if (e.button !== 0 || e.target.closest?.("button, input, select, textarea, a, [contenteditable='true']")) return;
    const tabId = tab.id;
    const tabRect = e.currentTarget.getBoundingClientRect();
    const offsetX = Math.max(8, Math.min(e.clientX - tabRect.left, 180));
    const offsetY = Math.max(6, Math.min(e.clientY - tabRect.top, 22));
    const x0 = e.clientX;
    const y0 = e.clientY;
    let dragging = false;
    const move = (ev) => {
      if (!dragging) {
        if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < TAB_DRAG_THRESHOLD_PX) return;
        dragging = true;
        dragTab = tabId;
        document.body.classList.add("dragging-tab");
      }
      ev.preventDefault();
      dragGhost = {
        tab,
        x: ev.clientX - offsetX,
        y: ev.clientY - offsetY,
      };
      dropMark = dropAt(ev.clientX, ev.clientY, tabId);
    };
    const finish = (commit) => {
      cancelDrag = null;
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", onUp);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("keydown", onKey);
      document.body.classList.remove("dragging-tab");
      const target = dropMark;
      dragTab = null;
      dragGhost = null;
      dropMark = null;
      if (!commit || !dragging || !target) return;
      const from = tabs.findIndex((tb) => tb.id === tabId);
      if (target.index !== from) onMoveTab(tabId, target.index);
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
</script>

<svelte:window onclick={() => { menu = null; newMenu = null; }} onkeydown={(e) => { if (e.key === "Escape" && (menu || newMenu)) { menu = null; newMenu = null; } }} />

<header class="bar" class:compact class:bare={!hasFeature("window")} data-tauri-drag-region>
  {#if showLogo}<button class="logo" title={t("Mostrar espacios (Ctrl+Shift+B)")} onclick={onShowNav}><img src={testing ? testingLogo : logo} alt="capy" width="18" height="18" /></button>{/if}
  <nav class="tabs" class:dropping={!!dragTab} bind:this={nav} data-tauri-drag-region>
    {#each tabs as tab, i (tab.id)}
      {@const a = agentOf(tab)}
      {@const icon = iconOf(tab) ?? (a ? { url: a.icon } : null)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="tab"
        class:active={tab.id === activeTab}
        class:dragging={dragTab === tab.id}
        data-drop-tab={tab.id}
        role="tab"
        tabindex="-1"
        aria-selected={tab.id === activeTab}
        ondragstart={(e) => e.preventDefault()}
        onmousedown={(e) => {
          if (e.button === 1) { e.preventDefault(); onCloseTab(tab.id); }
          else if (e.button === 0 && renaming?.id !== tab.id) {
            // `detail` counts clicks even where `dblclick` is lost (tabs are drag sources).
            if (e.detail === 2) { e.preventDefault(); startRename(tab.id); }
            else { onSelectTab(tab.id); startTabDrag(e, tab); }
          }
        }}
        oncontextmenu={(e) => openMenu(e, tab)}
      >
        {#if i < 9}<span class="index">{i + 1}</span>{/if}
        {#if icon || a}
          <span class="agent {a?.state ?? ''}" title={a ? `${a.name}: ${a.state}` : undefined}>
            <PanelIcon {icon} size={14} />
            {#if a}<span class="state"></span>{/if}
          </span>
        {/if}
        {#if renaming?.id === tab.id}
          <input
            class="rename"
            bind:value={renaming.value}
            use:focusSelect
            spellcheck="false"
            maxlength={MAX_TAB_TITLE}
            aria-label={t("Renombrar")}
            onmousedown={(e) => e.stopPropagation()}
            ondblclick={(e) => e.stopPropagation()}
            onkeydown={(e) => {
              if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); commitRename(true); }
              else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); cancelRename(true); }
            }}
            onblur={() => commitRename(false)}
          />
        {:else}
          <span class="label">{labelFor(tab)}</span>
        {/if}
        <button class="close" aria-label={t("Cerrar pestaña")} onmousedown={(e) => e.stopPropagation()} ondblclick={(e) => e.stopPropagation()} onclick={() => onCloseTab(tab.id)}><Icon name="close" size={12} /></button>
      </div>
    {/each}
    <button class="new" data-drop-newtab="" aria-label={t("Nueva pestaña")} title={launchOptions ? t("Nueva pestaña: terminal o agente") : null} aria-haspopup={launchOptions ? "menu" : null} aria-expanded={launchOptions ? !!newMenu : null} onclick={openNewMenu}><Icon name="plus" size={16} /></button>
    {#if onOpenSessions}<button class="new" title={tn(detachedCount, "1 terminal en curso sin panel aquí: abrirla", "{n} terminales en curso sin panel aquí: abrir una")} aria-label={t("Abrir una terminal en curso (abierta en otra ventana o navegador)")} onclick={onOpenSessions}><Icon name="terminal" size={14} /></button>{/if}
    {#if dropMark}<span class="tab-drop" style="left:{dropMark.x}px"></span>{/if}
  </nav>
  <span class="fill" data-tauri-drag-region></span>
  {#if onWebServe}
    <button class="tool" class:on={webServing} title={webServing ? t("capy-web activo: ver la URL o detenerlo") : t("Abrir esta máquina en un navegador (capy-web)")} aria-label="capy-web" onclick={onWebServe}>
      <Icon name="globe" size={14} />{#if webServing}<span class="live"></span>{/if}
    </button>
  {/if}
  {#if onWebPhone}
    <button class="tool" title={t("Conectar un teléfono con QR")} aria-label={t("Conectar un teléfono con QR")} onclick={onWebPhone}>
      <Icon name="qr" size={14} />
    </button>
  {/if}
  {#if !editorMode}
    <button class="tool" class:on={filesOpen} title={t("Mostrar u ocultar archivos (Ctrl+Shift+E)")} aria-label={t("Archivos")} onclick={onToggleFiles}>
      <Icon name="files" size={compact ? 18 : 14} />{#if !compact}{t("Archivos")}{/if}
    </button>
    {#if onToggleSkills && !compact}
      <button class="tool" class:on={skillsOpen} title={t("Skills y agentes")} aria-label={t("Skills y agentes")} aria-pressed={skillsOpen} onclick={onToggleSkills}>
        <Icon name="skills" size={14} />
      </button>
    {/if}
  {/if}
  {#if sideOpen !== null}
    <button class="tool pinned" class:on={sideOpen} data-drop-pinned="" title={t("Mostrar u ocultar los paneles fijados de este espacio")} aria-label={t("Fijado")} aria-pressed={sideOpen} onclick={onToggleSide}>
      <Icon name="pin" size={compact ? 18 : 14} />{#if !compact}{t("Fijado")}{/if}
    </button>
  {/if}
  {#if hasRepo || gitCount}
    <button class="git" class:on={gitOpen} title={t("Cambios de git (Ctrl+Shift+G)")} onclick={onToggleGit}>
      <Icon name="branch" size={14} /><span>{gitBranch ?? "HEAD"}</span>
      {#if gitCount}<span class="badge">{gitCount > 999 ? "999+" : gitCount}</span>{/if}
    </button>
  {:else}
    <!-- Always in its place: without a repository it says so instead of disappearing. -->
    <button class="git no-repo" class:on={gitOpen} title={t("La carpeta actual no es un repositorio git (Ctrl+Shift+G)")} onclick={onToggleGit}>
      <Icon name="branch" size={14} /><span>{t("Sin repositorio")}</span>
    </button>
  {/if}
  <WindowControls />
</header>

{#if dragGhost}
  {@const a = agentOf(dragGhost.tab)}
  {@const icon = iconOf(dragGhost.tab) ?? (a ? { url: a.icon } : null)}
  <div class="drag-ghost" style="transform:translate3d({dragGhost.x}px,{dragGhost.y}px,0) scale(1.03)">
    <PanelIcon {icon} size={14} />
    <span class="ghost-label">{labelFor(dragGhost.tab)}</span>
  </div>
{/if}

{#snippet agentItem(agent)}
  <button role="menuitem" class="launch" onclick={() => launch(agent)}>
    {#if agentIcon(agent.name)}<img src={agentIcon(agent.name)} alt="" width="14" height="14" />{/if}
    <span>{agent.name}</span>
  </button>
{/snippet}

{#if newMenu}
  <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_noninteractive_element_interactions -->
  <div class="menu" use:fitMenu={newMenu} use:focusFirst role="menu" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={menuKeys}>
    <button role="menuitem" class="launch" onclick={() => launch(null)}><Icon name="terminal" size={14} /><span>{t("Terminal")}</span></button>
    {#if launchOptions.used.length}<div class="sep"></div>{/if}
    {#each launchOptions.used as agent (agent.name)}{@render agentItem(agent)}{/each}
    {#if launchOptions.more.length}
      <div class="sep"></div>
      {#if newMenu.more}
        {#each launchOptions.more as agent (agent.name)}{@render agentItem(agent)}{/each}
      {:else}
        <button role="menuitem" class="launch muted" onclick={() => (newMenu = { ...newMenu, more: true })}><span>{t("Más agentes…")}</span></button>
      {/if}
    {/if}
  </div>
{/if}

{#if menu}
  <div class="menu" use:fitMenu={menu} role="menu">
    <button role="menuitem" onclick={() => startRename(menu.tab.id)}>{t("Renombrar")}</button>
    {#if menu.tab.title}
      <button role="menuitem" onclick={() => { onRenameTab(menu.tab.id, null); menu = null; }}>{t("Restablecer nombre")}</button>
    {/if}
    <button role="menuitem" class="danger" onclick={() => { onCloseTab(menu.tab.id); menu = null; }}>{t("Cerrar pestaña")}</button>
  </div>
{/if}

<style>
  .live { width: 6px; height: 6px; border-radius: 50%; background: var(--success); margin-left: 4px; }
  .bar { display: flex; align-items: center; gap: 2px; height: 40px; padding: 0 0 0 var(--gap); background: var(--bg-app); flex-shrink: 0; }
  /* Without window controls (capy-web) the last button would touch the edge. */
  .bar.bare { padding-right: var(--gap); }
  .bar.compact { height: 48px; }
  .bar.compact .tabs { flex: 1; overflow-x: auto; scrollbar-width: none; scroll-padding-right: 44px; }
  .bar.compact .tabs::-webkit-scrollbar { display: none; }
  .bar.compact .new { position: sticky; right: 0; z-index: 2; background: var(--bg-app); }
  .bar.compact .new:has(+ .new) { right: 42px; }
  .bar.compact .fill, .bar.compact .index, .bar.compact .git > span:not(.badge) { display: none; }
  .bar.compact .tab { flex-shrink: 0; height: 40px; max-width: 45vw; }
  .bar.compact .tab .close { width: 32px; height: 32px; }
  .bar.compact .new, .bar.compact .logo, .bar.compact .tool, .bar.compact .git { justify-content: center; flex-shrink: 0; min-width: 40px; height: 40px; padding: 0 6px; }
  .logo { display: grid; place-items: center; background: none; border: 0; height: 28px; padding: 0 8px; border-radius: var(--radius-ctl); cursor: pointer; }
  .logo:hover { background: var(--bg-hover); }
  .tool, .git { display: flex; align-items: center; gap: 6px; height: 28px; background: none; border: 0; padding: 0 10px; border-radius: var(--radius-ctl); color: var(--fg-muted); cursor: pointer; font: inherit; font-size: 12px; white-space: nowrap; transition: background var(--ease), color var(--ease); }
  .tool:hover, .git:hover { color: var(--fg); background: var(--bg-hover); }
  .tool.on, .git.on { color: var(--fg); background: var(--bg-selected); }
  .git.no-repo span { color: var(--fg-faint); font-style: italic; }
  .tabs { position: relative; display: flex; align-items: center; gap: 2px; min-width: 0; height: 100%; overflow: hidden; border-radius: var(--radius-ctl); transition: background var(--ease); }
  .tabs.dropping { background: color-mix(in srgb, var(--accent) 7%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 28%, transparent); }
  .tab { display: flex; align-items: center; gap: 6px; height: 28px; padding: 0 4px 0 10px; max-width: 220px; min-width: 0; border: 1px solid transparent; border-radius: var(--radius-ctl); color: var(--fg-muted); font-size: 12px; cursor: default; user-select: none; transition: background var(--ease), color var(--ease), opacity var(--ease), transform var(--ease), border-color var(--ease); }
  .tab:hover { color: var(--fg); background: var(--bg-hover); }
  .tab.active { background: var(--bg-selected); border-color: var(--line); color: var(--fg); }
  .tab.dragging { opacity: 0.35; border-style: dashed; border-color: var(--accent); background: color-mix(in srgb, var(--accent) 8%, transparent); transform: scale(0.97); }
  .tab-drop { position: absolute; top: 50%; width: 2px; height: 26px; margin-left: -1px; border-radius: 2px; background: var(--accent); box-shadow: 0 0 8px color-mix(in srgb, var(--accent) 65%, transparent); transform: translateY(-50%); pointer-events: none; z-index: 3; transition: left var(--ease); }
  .tab-drop::before, .tab-drop::after { content: ""; position: absolute; left: 50%; width: 6px; height: 6px; border-radius: 50%; background: var(--accent); transform: translateX(-50%); }
  .tab-drop::before { top: -3px; }
  .tab-drop::after { bottom: -3px; }
  :global(body.dragging-tab), :global(body.dragging-tab *) { cursor: grabbing !important; user-select: none; }
  .index { font-family: var(--font-mono); font-size: 10px; color: var(--fg-faint); }
  .agent { position: relative; display: grid; place-items: center; flex-shrink: 0; }
  .agent .state { position: absolute; right: -2px; bottom: -2px; width: 6px; height: 6px; border-radius: 50%; background: var(--accent); box-shadow: 0 0 0 1.5px var(--bg-app); }
  .agent.waiting .state { background: var(--warning); }
  .agent.done .state { background: var(--success); }
  .agent.idle .state { display: none; }
  .label { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .rename { width: 120px; min-width: 60px; max-width: 160px; height: 20px; padding: 0 5px; background: var(--bg-raised); color: var(--fg); border: 1px solid var(--accent); border-radius: var(--radius-chip); font: inherit; outline: none; user-select: text; }
  .close { display: grid; place-items: center; flex-shrink: 0; background: none; border: 0; width: 18px; height: 18px; border-radius: var(--radius-chip); padding: 0; color: var(--fg-muted); cursor: pointer; visibility: hidden; }
  .tab:hover .close, .tab.active .close { visibility: visible; }
  .close:hover { background: var(--bg-hover); color: var(--fg); }
  .new { display: grid; place-items: center; flex-shrink: 0; background: none; border: 0; width: 28px; height: 28px; border-radius: var(--radius-ctl); color: var(--fg-muted); cursor: pointer; }
  .new:hover { color: var(--fg); background: var(--bg-hover); }
  .fill { flex: 1; align-self: stretch; }
  .badge { min-width: 16px; padding: 0 5px; border-radius: 8px; background: var(--accent); color: var(--accent-fg); font-size: 10px; line-height: 16px; text-align: center; font-variant-numeric: tabular-nums; }
  .menu { position: fixed; z-index: 60; min-width: 170px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); padding: 4px; display: flex; flex-direction: column; box-shadow: var(--shadow-pop); }
  .menu button { background: none; border: 0; font: inherit; cursor: pointer; text-align: left; height: var(--row-h); padding: 0 10px; border-radius: var(--radius-chip); color: var(--fg); transition: background var(--ease), color var(--ease); }
  .menu button:hover { background: var(--bg-hover); }
  .menu button.launch { display: flex; align-items: center; gap: 8px; }
  .menu button.muted { color: var(--fg-muted); }
  .menu .sep { height: 1px; margin: 4px 6px; background: var(--line); }
  .menu button.danger:hover { color: var(--danger); }
  @media (pointer: coarse) {
    .tool { min-width: 40px; height: 40px; justify-content: center; }
  }
</style>
