<script>
  // Opens a page in a panel: address, installed browser and capy profile (or a clean session).
  // With a name it is also saved as a web panel; the saved ones are opened, edited and deleted here.
  import { onMount } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import Combo from "@/lib/Combo.svelte";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { CLEAN, cleanPanelName, isProfileName, panelBrowser, panelUrl, profileChoices, profileFrom, profileKey, profileOptions } from "@/browser/webPanels.js";

  let { url: initialUrl = "", current = null, last = null, webPanels = [], onOpen, onWebPanel, onSave, onDelete, onClose } = $props();

  let url = $state(initialUrl);
  let browsers = $state(null);
  let browserId = $state("");
  let profile = $state("");
  let newProfile = $state("");
  let name = $state("");
  /** Opens in the user's own browser instead of a panel. */
  let inWindow = $state(false);
  let userBrowsers = $state([]);
  /** Browser and profile of the user for that window; none, the last ones used. */
  let own = $state({ browser: null, profile: null });
  /** Name of the saved web panel being edited. */
  let editing = $state(null);
  let error = $state("");
  let input;

  const browser = $derived(browsers?.find((b) => b.id === browserId) ?? null);
  const profiles = $derived(profileChoices(browser, profile));

  onMount(async () => {
    input?.focus();
    input?.select();
    invoke("web_browsers").then((list) => (userBrowsers = list)).catch(() => {});
    browsers = await invoke("browser_list").catch((e) => { error = String(e); return []; });
    choose(current);
  });

  function choose(wanted) {
    const choice = panelBrowser(browsers ?? [], wanted, last);
    if (choice) ({ browser: browserId, profile } = choice);
  }

  function edit(panel) {
    ({ url, name, window: inWindow } = panel ?? { url: "", name: "", window: false });
    editing = panel?.name ?? null;
    own = inWindow ? { browser: panel.browser, profile: panel.profile } : { browser: null, profile: null };
    newProfile = error = "";
    choose(inWindow ? null : panel);
    input?.focus();
  }

  function remove() {
    onDelete(editing);
    edit(null);
  }

  function open() {
    const target = panelUrl(url);
    if (!target) return (error = t("Un panel solo abre direcciones https o http locales."));
    const typed = newProfile.trim();
    if (!inWindow && typed && !isProfileName(typed)) return (error = t("Nombre de perfil inválido: usa letras, números, - y _"));
    if (!inWindow && !browser) return;
    const panel = { url: target, name: cleanPanelName(name), window: inWindow, ...(inWindow ? own : { browser: browserId, profile: typed || profile }) };
    if (editing !== null && !panel.name) return (error = t("Escribe un nombre para el panel web."));
    if (panel.name && panel.name !== editing && webPanels.some((p) => p.name === panel.name)) return (error = t("Ya hay un panel web con ese nombre."));
    if (panel.name) onSave(panel, editing);
    if (editing !== null) return edit(null);
    if (inWindow) onWebPanel(panel);
    else onOpen(panel);
  }

  function onKeyDown(e) {
    // Already used by the profile list.
    if (e.defaultPrevented) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); onClose(); }
    if (e.key === "Enter" && e.target.tagName === "INPUT") { e.preventDefault(); open(); }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="backdrop" onmousedown={onClose} onkeydown={onKeyDown}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={t("Panel web")} tabindex="-1" onmousedown={(e) => e.stopPropagation()}>
    <header>
      <Icon name="globe" size={15} />
      <span class="title">{current ? t("Navegador y perfil del panel") : editing !== null ? t("Editar «{name}»", { name: editing }) : t("Panel web nuevo")}</span>
      <button class="x" aria-label={t("Cerrar")} onclick={onClose}><Icon name="close" size={12} /></button>
    </header>
    <input bind:this={input} bind:value={url} spellcheck="false" aria-label={t("Dirección")} placeholder={t("https://… o localhost:3000")} oninput={() => (error = "")} />
    {#if !current}
      <input bind:value={name} spellcheck="false" maxlength="60" aria-label={t("Nombre")} placeholder={editing !== null ? t("Nombre") : t("Nombre (opcional): lo guarda en la paleta")} oninput={() => (error = "")} />
      <p class="label">{t("Dónde se abre")}</p>
      <div class="chips">
        <button class="chip" class:on={!inWindow} onclick={() => (inWindow = false)}>{t("En un panel")}</button>
        <button class="chip" class:on={inWindow} title={t("Con tus perfiles y sesiones. Para sitios que rechazan un navegador sin ventana, como Claude.")} onclick={() => (inWindow = true)}>{t("En una ventana de tu navegador")}</button>
      </div>
    {/if}
    {#if inWindow}
      <p class="label">{t("Perfil")}</p>
      <Combo wide value={profileKey(own.browser, own.profile)} options={profileOptions({ window: true, ...own }, [], userBrowsers, t)} onChange={(v) => (own = profileFrom(v))} />
      <p class="hint">{t("Con tus perfiles y sesiones. Para sitios que rechazan un navegador sin ventana, como Claude.")}</p>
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
      <button class="primary" disabled={(!inWindow && !browser) || !url.trim()} onclick={open}>{current ? t("Aplicar") : editing !== null ? t("Guardar") : name.trim() ? t("Guardar y abrir") : t("Abrir")}</button>
    </div>
    {#if !current && webPanels.length}
      <p class="label">{t("Paneles web guardados")}</p>
      <ul>
        {#each webPanels as panel (panel.name)}
          <li class:on={panel.name === editing}>
            <button class="saved" title={t("Abrir")} onclick={() => onWebPanel(panel)}><span>{panel.name}{panel.window ? " ↗" : ""}</span><code>{panel.url}</code></button>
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
  .label { margin: 8px 0 0; font-size: 11px; color: var(--fg-muted); }
  .hint { margin: 0; font-size: 11px; color: var(--fg-faint); }
  .error { margin: 4px 0 0; font-size: 12px; color: var(--danger); }
  ul { list-style: none; margin: 0; padding: 0; max-height: 180px; overflow-y: auto; }
  li { display: flex; align-items: center; gap: 4px; border-radius: var(--radius-ctl); }
  li:hover, li.on { background: var(--bg-hover); }
  .saved { flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px; padding: 0 8px; background: none; border-color: transparent; text-align: left; }
  .saved span { flex-shrink: 0; max-width: 50%; overflow: hidden; text-overflow: ellipsis; }
  .saved code { min-width: 0; overflow: hidden; text-overflow: ellipsis; font-family: var(--font-mono); font-size: 11px; color: var(--fg-faint); }
  .edit { height: 24px; padding: 0 8px; background: none; border-color: transparent; color: var(--fg-muted); font-size: 12px; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { height: 26px; padding: 0 10px; font-size: 12px; }
  .chip.on { border-color: var(--accent); color: var(--accent); background: var(--bg-selected); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
  button { white-space: nowrap; height: 30px; border-radius: var(--radius-ctl); padding: 0 14px; cursor: pointer; border: 1px solid var(--line); background: var(--bg-selected); color: var(--fg); font: inherit; transition: background var(--ease), filter var(--ease); }
  button:hover:not(:disabled) { background: var(--bg-hover); }
  button:disabled { opacity: 0.45; cursor: default; }
  .ghost { background: none; border-color: transparent; color: var(--fg-muted); margin-right: auto; padding: 0 8px; }
  .danger { color: var(--danger); }
  .primary { background: var(--accent); border-color: transparent; color: var(--accent-fg); font-weight: 600; }
  .primary:hover:not(:disabled) { background: var(--accent); filter: brightness(1.1); }
</style>
