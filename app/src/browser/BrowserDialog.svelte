<script>
  // Opens a page in a panel: address, installed browser and capy profile (or a clean session).
  import { onMount } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { CLEAN, isProfileName, panelBrowser, panelUrl, profileChoices } from "@/browser/webPanels.js";

  let { url: initialUrl = "", current = null, last = null, webPanels = [], onOpen, onWebPanel, onClose } = $props();

  let url = $state(initialUrl);
  let browsers = $state(null);
  let browserId = $state("");
  let profile = $state("");
  let newProfile = $state("");
  let error = $state("");
  let input;

  const browser = $derived(browsers?.find((b) => b.id === browserId) ?? null);
  const profiles = $derived(profileChoices(browser, profile));

  onMount(async () => {
    input?.focus();
    input?.select();
    browsers = await invoke("browser_list").catch((e) => { error = String(e); return []; });
    const choice = panelBrowser(browsers, current, last);
    if (choice) ({ browser: browserId, profile } = choice);
  });

  function open() {
    const target = panelUrl(url);
    if (!target) return (error = t("Un panel solo abre direcciones https o http locales."));
    const name = newProfile.trim();
    if (name && !isProfileName(name)) return (error = t("Nombre de perfil inválido: usa letras, números, - y _"));
    if (!browser) return;
    onOpen({ url: target, browser: browserId, profile: name || profile });
  }

  function onKeyDown(e) {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); onClose(); }
    if (e.key === "Enter" && e.target.tagName === "INPUT") { e.preventDefault(); open(); }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="backdrop" onmousedown={onClose} onkeydown={onKeyDown}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={t("Abrir en un panel")} tabindex="-1" onmousedown={(e) => e.stopPropagation()}>
    <header>
      <Icon name="globe" size={15} />
      <span class="title">{current ? t("Navegador y perfil del panel") : t("Abrir en un panel")}</span>
      <button class="x" aria-label={t("Cerrar")} onclick={onClose}><Icon name="close" size={12} /></button>
    </header>
    <input bind:this={input} bind:value={url} spellcheck="false" aria-label={t("Dirección")} placeholder={t("https://… o localhost:3000")} oninput={() => (error = "")} />
    {#if !current && webPanels.length}
      <p class="label">{t("Paneles web")}</p>
      <div class="chips">
        {#each webPanels as panel (panel.name)}
          <button class="chip" title={panel.url} onclick={() => onWebPanel(panel)}>{panel.name}{panel.window ? " ↗" : ""}</button>
        {/each}
      </div>
    {/if}
    {#if browsers === null}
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
      <button class="ghost" onclick={onClose}>{t("Cancelar")}</button>
      <button class="primary" disabled={!browser || !url.trim()} onclick={open}>{current ? t("Aplicar") : t("Abrir")}</button>
    </div>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 70; background: rgb(0 0 0 / 0.45); }
  .dialog { position: absolute; left: 0; right: 0; margin: 0 auto; top: 18%; width: min(460px, calc(100% - 32px)); background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); padding: 14px 18px 16px; box-shadow: var(--shadow-pop); display: flex; flex-direction: column; gap: 6px; }
  header { display: flex; align-items: center; gap: 8px; color: var(--accent); margin-bottom: 4px; }
  .title { flex: 1; font-weight: 600; color: var(--fg); }
  .x { height: 24px; width: 24px; padding: 0; display: grid; place-items: center; background: none; border: 0; }
  input { height: 32px; padding: 0 10px; border-radius: var(--radius-ctl); border: 1px solid var(--line); background: var(--bg-app); color: var(--fg); font-family: var(--font-mono); font-size: 12px; outline: none; }
  input:focus { border-color: var(--accent); }
  .new { width: 130px; height: 26px; }
  .label { margin: 8px 0 0; font-size: 11px; color: var(--fg-muted); }
  .hint { margin: 0; font-size: 11px; color: var(--fg-faint); }
  .error { margin: 4px 0 0; font-size: 12px; color: var(--danger); }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { height: 26px; padding: 0 10px; font-size: 12px; }
  .chip.on { border-color: var(--accent); color: var(--accent); background: var(--bg-selected); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
  button { white-space: nowrap; height: 30px; border-radius: var(--radius-ctl); padding: 0 14px; cursor: pointer; border: 1px solid var(--line); background: var(--bg-selected); color: var(--fg); font: inherit; transition: background var(--ease), filter var(--ease); }
  button:hover:not(:disabled) { background: var(--bg-hover); }
  button:disabled { opacity: 0.45; cursor: default; }
  .ghost { background: none; border-color: transparent; color: var(--fg-muted); margin-right: auto; padding: 0 8px; }
  .primary { background: var(--accent); border-color: transparent; color: var(--accent-fg); font-weight: 600; }
  .primary:hover:not(:disabled) { background: var(--accent); filter: brightness(1.1); }
</style>
