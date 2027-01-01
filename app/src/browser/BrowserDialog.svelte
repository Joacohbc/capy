<script>
  // Opens a page: in a panel, with an installed browser and a capy profile (or a clean session), or
  // in the user's own browser, as a window or with its tabs (also without an address).
  // With a name it is also saved as a web panel; the saved ones are opened, edited and deleted here.
  import { onMount, tick, untrack } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import { readText } from "@/lib/clipboard.js";
  import { hasFeature } from "@/lib/platform.js";
  import { CLIPBOARD_URL, normalizeWebUrl } from "@/lib/webUrl.js";
  import Combo from "@/lib/Combo.svelte";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { CLEAN, cleanPanelName, isProfileName, panelBrowser, panelUrl, profileChoices, profileFrom, profileKey, profileOptions } from "@/browser/webPanels.js";

  let { url: initialUrl = "", place: initialPlace = "panel", current = null, last = null, webPanels = [], onOpen, onLaunch, onWebPanel, onSave, onDelete, onClose } = $props();

  const desktop = hasFeature("desktopApps");
  let url = $state(initialUrl);
  let browsers = $state(null);
  let browserId = $state("");
  let profile = $state("");
  let newProfile = $state("");
  let name = $state("");
  /** Where it opens: "panel", or the user's own browser as a "window" of the page or with its tabs ("browser"). */
  let place = $state(untrack(() => (desktop ? initialPlace : "panel")));
  let fromClipboard = $state(false);
  let ports = $state([]);
  /** null until they are known. */
  let userBrowsers = $state(null);
  /** Browser and profile of the user for it; none, the last ones used. */
  let own = $state({ browser: null, profile: null });
  /** Name of the saved web panel being edited. */
  let editing = $state(null);
  let error = $state("");
  let input;

  const browser = $derived(browsers?.find((b) => b.id === browserId) ?? null);
  const inPanel = $derived(place === "panel");
  /** Only a browser of the user can open without an address: the system one needs a link. */
  const opensAlone = $derived(place === "browser" && userBrowsers?.length !== 0);
  const canOpen = $derived(inPanel ? browser && url.trim() : opensAlone || url.trim());
  const profiles = $derived(profileChoices(browser, profile));
  const savedPanels = $derived(desktop ? webPanels : webPanels.filter((panel) => !panel.window));

  onMount(async () => {
    input?.focus();
    input?.select();
    if (!url && !current) offerClipboard();
    if (!current) {
      invoke("sys_ports", { id: "ports-monitor" })
        .then((list) => (ports = list.filter((p) => p.http && p.pid).sort((a, b) => a.port - b.port)))
        .catch(() => {});
    }
    if (desktop) invoke("web_browsers").then((list) => (userBrowsers = list)).catch(() => (userBrowsers = []));
    else userBrowsers = [];
    browsers = await invoke("browser_list").catch((e) => { error = String(e); return []; });
    choose(current);
  });

  async function offerClipboard() {
    const text = (await readText().catch(() => "")).trim();
    if (url || editing !== null || text.length > 2048 || !CLIPBOARD_URL.test(text)) return;
    url = normalizeWebUrl(text) ?? "";
    fromClipboard = url !== "";
    await tick();
    if (fromClipboard) input?.select();
  }

  function setUrl(next) {
    url = next;
    onAddress();
  }

  function setPlace(next) {
    place = next;
    // What one place refuses, another may accept.
    error = "";
  }

  function onAddress() {
    fromClipboard = false;
    error = "";
  }

  function choose(wanted) {
    const choice = panelBrowser(browsers ?? [], wanted, last);
    if (choice) ({ browser: browserId, profile } = choice);
  }

  function edit(panel) {
    ({ url, name } = panel ?? { url: "", name: "" });
    place = panel?.window && desktop ? "window" : "panel";
    fromClipboard = false;
    editing = panel?.name ?? null;
    own = panel?.window ? { browser: panel.browser, profile: panel.profile } : { browser: null, profile: null };
    newProfile = error = "";
    choose(panel?.window ? null : panel);
    input?.focus();
  }

  function remove() {
    onDelete(editing);
    edit(null);
  }

  function launch(app) {
    const target = normalizeWebUrl(url);
    if (!target && (app || !opensAlone || url.trim())) return (error = t("URL inválida: usa http:// o https://"));
    onLaunch({ url: target, app, ...own });
  }

  function open() {
    const inWindow = place === "window";
    const isSaved = editing !== null || (place !== "browser" && name.trim() !== "");
    if (!inPanel && !isSaved) return launch(inWindow);
    const target = panelUrl(url);
    if (!target) return (error = isSaved ? t("Un panel web guardado solo admite direcciones https o http locales.") : t("Un panel solo abre direcciones https o http locales."));
    const typed = newProfile.trim();
    if (!inWindow && typed && !isProfileName(typed)) return (error = t("Nombre de perfil inválido: usa letras, números, - y _"));
    if (!inWindow && !browser) return;
    const panel = { url: target, name: cleanPanelName(name), window: inWindow, ...(inWindow ? own : { browser: browserId, profile: typed || profile }) };
    if (editing !== null && !panel.name) return (error = t("Escribe un nombre para el panel web."));
    if (panel.name && panel.name !== editing && webPanels.some((p) => p.name === panel.name)) return (error = t("Ya hay un panel web con ese nombre."));
    if (panel.name) onSave(panel, editing);
    if (editing !== null) return edit(null);
    if (inWindow) launch(true);
    else onOpen(panel);
  }

  function openWindow() {
    if (!desktop) return open();
    // The name is hidden there, and it is not saved.
    if (place === "browser") return launch(true);
    place = "window";
    open();
  }

  function onKeyDown(e) {
    // Already used by the profile list.
    if (e.defaultPrevented) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); onClose(); }
    const inNewWindow = e.ctrlKey && !current && editing === null;
    if (e.key === "Enter" && (inNewWindow || e.target.tagName === "INPUT")) { e.preventDefault(); if (inNewWindow) openWindow(); else open(); }
  }

  /** After picking with the mouse, Enter opens. With the keyboard the focus stays where the user is. */
  function onClick(e) {
    if (e.detail > 0 && e.target.closest(".chip")) input?.focus();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="backdrop" onmousedown={onClose} onkeydown={onKeyDown}>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div class="dialog" role="dialog" aria-modal="true" aria-label={t("Abrir una página")} tabindex="-1" onmousedown={(e) => e.stopPropagation()} onclick={onClick}>
    <header>
      <Icon name="globe" size={15} />
      <span class="title">{current ? t("Navegador y perfil del panel") : editing !== null ? t("Editar «{name}»", { name: editing }) : t("Abrir una página")}</span>
      <button class="x" aria-label={t("Cerrar")} onclick={onClose}><Icon name="close" size={12} /></button>
    </header>
    <input bind:this={input} bind:value={url} spellcheck="false" aria-label={t("Dirección")} placeholder={opensAlone ? t("Pega un link o déjalo vacío para abrir el navegador…") : t("https://… o localhost:3000")} oninput={onAddress} />
    {#if fromClipboard}<p class="hint">{t("Link del portapapeles")}</p>{/if}
    {#if !current}
      {#if ports.length}
        <p class="label">{t("Puertos HTTP activos")}</p>
        <div class="chips">
          {#each ports as p (p.port)}
            {@const target = `http://localhost:${p.port}/`}
            <button class="chip" class:on={url === target} title="{target}\n{p.name}" onclick={() => setUrl(target)}>:{p.port} <span class="dim">{p.name}</span></button>
          {/each}
        </div>
      {/if}
      <p class="label">{t("Dónde se abre")}</p>
      <div class="chips">
        <button class="chip" class:on={inPanel} onclick={() => setPlace("panel")}>{t("En un panel")}</button>
        {#if desktop}
        <button class="chip" class:on={place === "window"} title={t("Abre el link en una ventana propia, sin pestañas ni barra de direcciones")} onclick={() => setPlace("window")}>{t("En una ventana")}</button>
        {#if editing === null}<button class="chip" class:on={place === "browser"} onclick={() => setPlace("browser")}>{t("En tu navegador")}</button>{/if}
        {/if}
      </div>
      {#if place !== "browser"}<input bind:value={name} spellcheck="false" maxlength="60" aria-label={t("Nombre")} placeholder={editing !== null ? t("Nombre") : t("Nombre (opcional): lo guarda en la paleta")} oninput={() => (error = "")} />{/if}
    {/if}
    {#if !inPanel}
      <p class="label">{t("Perfil")}</p>
      <Combo wide value={profileKey(own.browser, own.profile)} options={profileOptions({ window: true, ...own }, [], userBrowsers ?? [], t)} onChange={(v) => (own = profileFrom(v))} />
      <p class="hint">{t("Con tus perfiles y sesiones. Para sitios que rechazan un navegador sin ventana, como Claude.")}</p>
      {#if userBrowsers?.length === 0}<p class="hint">{t("No se encontró ningún navegador Chromium: se usa el navegador del sistema.")}</p>{/if}
    {:else if browsers === null}
      <p class="hint">{t("Buscando navegadores…")}</p>
    {:else if !browsers.length}
      <p class="error">{t("No se encontró ningún navegador Chromium (Chrome, Chromium, Brave, Vivaldi, Edge u Opera).")}</p>
    {:else}
      <p class="label">{t("Navegador")}</p>
      <div class="chips">
        {#each browsers as b (b.id)}
          <button class="chip" class:on={b.id === browserId} onclick={() => (browserId = b.id)}>{b.name}</button>
        {/each}
      </div>
      <p class="label">{t("Perfil")}</p>
      <div class="chips">
        {#each profiles as name (name)}
          <button class="chip" class:on={!newProfile.trim() && name === profile} title={name === CLEAN ? t("temporal, sin cookies") : ""} onclick={() => { profile = name; newProfile = ""; }}>{name === CLEAN ? t("Sesión limpia") : name}</button>
        {/each}
        <input class="new" bind:value={newProfile} spellcheck="false" maxlength="40" aria-label={t("Perfil nuevo")} placeholder={t("Perfil nuevo…")} oninput={() => (error = "")} />
      </div>
      <p class="hint">{t("Los perfiles son de capy, aparte de los tuyos: el navegador no permite controlar tu perfil habitual.")}</p>
    {/if}
    {#if error}<p class="error">{error}</p>{/if}
    <div class="actions">
      {#if editing !== null}
        <button class="ghost danger" onclick={remove}>{t("Borrar")}</button>
        <button onclick={() => edit(null)}>{t("Cancelar")}</button>
      {:else}
        <button class="ghost" onclick={onClose}>{t("Cancelar")}</button>
      {/if}
      <button class="primary" disabled={!canOpen} onclick={open}>{current ? t("Aplicar") : editing !== null ? t("Guardar") : place !== "browser" && name.trim() ? t("Guardar y abrir") : t("Abrir")}</button>
    </div>
    {#if !current && editing === null}<p class="keys"><kbd>Enter</kbd> {t("abrir")} {#if desktop}· <kbd>Ctrl+Enter</kbd> {t("en una ventana")} {/if}· <kbd>Esc</kbd> {t("cerrar")}</p>{/if}
    {#if !current && savedPanels.length}
      <p class="label">{t("Paneles web guardados")}</p>
      <ul>
        {#each savedPanels as panel (panel.name)}
          <li class:on={panel.name === editing}>
            <button class="saved" title={t("Abrir")} onclick={() => onWebPanel(panel)}><span class="name">{panel.name}</span>{#if panel.window}<Icon name="external" size={12} />{/if}<code>{panel.url}</code></button>
            <button class="edit" onclick={() => edit(panel)}>{t("Editar")}</button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 70; background: rgb(0 0 0 / 0.45); }
  .dialog { position: absolute; left: 0; right: 0; margin: 0 auto; top: 12%; max-height: 82%; overflow-y: auto; width: min(460px, calc(100% - 32px)); background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); padding: 14px 18px 16px; box-shadow: var(--shadow-pop); display: flex; flex-direction: column; gap: 6px; }
  header { display: flex; align-items: center; gap: 8px; color: var(--accent); margin-bottom: 4px; }
  .title { flex: 1; font-weight: 600; color: var(--fg); }
  .x { height: 24px; width: 24px; padding: 0; display: grid; place-items: center; background: none; border: 0; }
  input { height: 32px; padding: 0 10px; border-radius: var(--radius-ctl); border: 1px solid var(--line); background: var(--bg-app); color: var(--fg); font-family: var(--font-mono); font-size: 12px; outline: none; }
  input:focus { border-color: var(--accent); }
  .new { width: 130px; height: 26px; }
  .label { margin: 8px 0 0; font-size: 11px; font-weight: 600; color: var(--fg-muted); }
  .hint { margin: 0; font-size: 11px; color: var(--fg-faint); }
  .error { margin: 4px 0 0; font-size: 12px; color: var(--danger); }
  ul { list-style: none; margin: 0; padding: 0; max-height: 180px; overflow-y: auto; }
  li { display: flex; align-items: center; gap: 4px; border-radius: var(--radius-ctl); }
  li:hover, li.on { background: var(--bg-hover); }
  .saved { flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px; padding: 0 8px; background: none; border-color: transparent; text-align: left; }
  .saved .name { flex-shrink: 0; max-width: 50%; overflow: hidden; text-overflow: ellipsis; }
  .saved :global(svg) { flex-shrink: 0; color: var(--fg-faint); }
  .saved code { min-width: 0; overflow: hidden; text-overflow: ellipsis; font-family: var(--font-mono); font-size: 11px; color: var(--fg-faint); }
  .edit { height: 24px; padding: 0 8px; background: none; border-color: transparent; color: var(--fg-muted); font-size: 12px; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { height: 26px; padding: 0 10px; font-size: 12px; }
  .chip.on { border-color: var(--accent); color: var(--accent); background: var(--bg-selected); }
  .dim { color: var(--fg-muted); }
  .keys { margin: 6px 0 0; text-align: right; font-size: 11px; color: var(--fg-faint); }
  kbd { font-family: var(--font-mono); font-size: 11px; opacity: 0.7; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
  button { white-space: nowrap; height: 30px; border-radius: var(--radius-ctl); padding: 0 14px; cursor: pointer; border: 1px solid var(--line); background: var(--bg-selected); color: var(--fg); font: inherit; transition: background var(--ease), filter var(--ease); }
  button:hover:not(:disabled) { background: var(--bg-hover); }
  button:disabled { opacity: 0.45; cursor: default; }
  .ghost { background: none; border-color: transparent; color: var(--fg-muted); margin-right: auto; padding: 0 8px; }
  .danger { color: var(--danger); }
  .primary { background: var(--accent); border-color: transparent; color: var(--accent-fg); font-weight: 600; }
  .primary:hover:not(:disabled) { background: var(--accent); filter: brightness(1.1); }
</style>
