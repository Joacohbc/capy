<script>
  // Opens a link (or just the browser) in an installed Chromium browser and profile: as a normal
  // window, as an app window, or in a throwaway clean session. Esc or clicking outside closes it.
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { readText } from "@tauri-apps/plugin-clipboard-manager";
  import Combo from "@/lib/Combo.svelte";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { normalizeWebUrl, CLIPBOARD_URL, choiceFor, rememberChoice, webHost } from "@/lib/webUrl.js";

  let { url: initialUrl = "", onClose } = $props();

  const BROWSER_KEY = "capy.web.browser";
  const PROFILE_KEY = "capy.web.profile";
  const DOMAINS_KEY = "capy.web.domains";
  const remembered = (key, fallback) => { try { return localStorage.getItem(key) ?? fallback; } catch { return fallback; } };
  const remember = (key, value) => { try { localStorage.setItem(key, value); } catch {} };

  let url = $state(normalizeWebUrl(initialUrl) ?? "");
  let fromClipboard = $state(false);
  let browsers = $state(null);
  let browserId = $state(remembered(BROWSER_KEY, ""));
  let profileId = $state(remembered(PROFILE_KEY, "Default"));
  let ports = $state([]);
  let error = $state("");
  let input;
  let appliedHost = null;

  const domains = (() => { try { return JSON.parse(remembered(DOMAINS_KEY, "{}")) ?? {}; } catch { return {}; } })();

  // The browser and profile last used for the link's domain win over the global last choice;
  // applied once per domain, so picking by hand afterwards sticks.
  $effect(() => {
    const host = webHost(url);
    if (host === appliedHost) return;
    appliedHost = host;
    const choice = choiceFor(domains, url);
    if (choice) { browserId = choice.browser; profileId = choice.profile; }
  });

  const browser = $derived(browsers?.find((b) => b.id === browserId) ?? browsers?.[0] ?? null);
  const profiles = $derived(browser?.profiles ?? []);
  const profile = $derived(profiles.find((p) => p.id === profileId) ?? profiles.find((p) => p.id === "Default") ?? profiles[1] ?? profiles[0] ?? null);
  const profileOptions = $derived(profiles.map((p) => ({ value: p.id, label: p.id === "clean" ? t("Sesión limpia") : p.name, hint: p.id === "clean" ? t("temporal, sin cookies") : p.email })));

  onMount(async () => {
    input?.focus();
    if (!url) {
      const clip = (await readText().catch(() => "")).trim();
      const found = clip.length <= 2048 && CLIPBOARD_URL.test(clip) ? normalizeWebUrl(clip) : null;
      if (found && !url) { url = found; fromClipboard = true; }
    }
    invoke("sys_ports", { id: "ports-monitor" })
      .then((list) => (ports = list.filter((p) => p.http && p.pid).sort((a, b) => a.port - b.port)))
      .catch(() => {});
    browsers = await invoke("web_browsers").catch(() => []);
  });

  function pickBrowser(id) {
    browserId = id;
    remember(BROWSER_KEY, id);
  }

  function pickProfile(id) {
    profileId = id;
    remember(PROFILE_KEY, id);
  }

  async function open(app) {
    error = "";
    const raw = url.trim();
    const target = raw ? normalizeWebUrl(raw) : null;
    if (raw && !target) return (error = t("URL inválida: usa http:// o https://"));
    if (app && !target) return (error = t("Escribe un link para abrirlo como app"));
    try {
      await invoke("web_launch", { browser: browser.id, profile: profile.id, url: target, app });
      if (target) remember(DOMAINS_KEY, JSON.stringify(rememberChoice(domains, target, { browser: browser.id, profile: profile.id })));
      onClose();
    } catch (e) {
      error = String(e);
    }
  }

  function onKeyDown(e) {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); onClose(); }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="backdrop" onmousedown={onClose} onkeydown={onKeyDown}>
  <div class="dialog" role="dialog" aria-modal="true" tabindex="-1" onmousedown={(e) => e.stopPropagation()}>
    <header>
      <Icon name="globe" size={15} />
      <span class="title">{t("Abrir en navegador")}</span>
      <button class="x" aria-label={t("Cerrar")} onclick={onClose}><Icon name="close" size={12} /></button>
    </header>

    <input
      bind:this={input}
      bind:value={url}
      spellcheck="false"
      placeholder={t("Pega un link o déjalo vacío para abrir el navegador…")}
      oninput={() => { fromClipboard = false; error = ""; }}
      onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); open(e.ctrlKey); } }}
    />
    {#if fromClipboard}<p class="hint">{t("Link del portapapeles")}</p>{/if}

    {#if ports.length}
      <p class="label">{t("Puertos HTTP activos")}</p>
      <div class="chips">
        {#each ports as p (p.port)}
          {@const target = `http://localhost:${p.port}`}
          <button class="chip" class:on={url === `${target}/`} title="{target}\n{p.name}" onclick={() => { url = `${target}/`; fromClipboard = false; error = ""; }}>:{p.port} <span class="dim">{p.name}</span></button>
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
          <button class="chip" class:on={b.id === browser?.id} onclick={() => pickBrowser(b.id)}>{b.name}</button>
        {/each}
      </div>
      <p class="label">{t("Perfil")}</p>
      <Combo value={profile?.id ?? ""} options={profileOptions} wide onChange={pickProfile} />
    {/if}

    {#if error}<p class="error">{error}</p>{/if}

    <div class="actions">
      <button class="ghost" onclick={onClose}>{t("Cancelar")}</button>
      <button disabled={!browser || !url.trim()} title={url.trim() ? t("Abre el link en una ventana propia, sin pestañas ni barra de direcciones") : t("Escribe un link para abrirlo como app")} onclick={() => open(true)}>{t("Abrir como app")}</button>
      <button class="primary" disabled={!browser} onclick={() => open(false)}>{url.trim() ? t("Abrir link") : t("Abrir navegador")} ↗</button>
    </div>
    <p class="keys"><kbd>Enter</kbd> {t("abrir")} · <kbd>Ctrl+Enter</kbd> {t("como app")} · <kbd>Esc</kbd> {t("cerrar")}</p>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 70; background: rgb(0 0 0 / 0.45); }
  .dialog { position: absolute; left: 0; right: 0; margin: 0 auto; top: 18%; width: min(460px, calc(100% - 32px)); background: var(--bg-raised); border: 1px solid var(--line); border-radius: 10px; padding: 14px 18px 16px; box-shadow: var(--shadow-pop); display: flex; flex-direction: column; gap: 6px; }
  header { display: flex; align-items: center; gap: 8px; color: var(--accent); margin-bottom: 4px; }
  .title { flex: 1; font-weight: 600; color: var(--fg); }
  .x { height: 24px; width: 24px; padding: 0; display: grid; place-items: center; background: none; border: 0; }
  input { height: 32px; padding: 0 10px; border-radius: var(--radius-ctl); border: 1px solid var(--line); background: var(--bg-app); color: var(--fg); font: inherit; font-family: var(--font-mono); font-size: 12px; outline: none; }
  input:focus { border-color: var(--accent); }
  .label { margin: 8px 0 0; font-size: 11px; color: var(--fg-muted); }
  .hint { margin: 0; font-size: 11px; color: var(--accent); }
  .error { margin: 4px 0 0; font-size: 12px; color: var(--danger); }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { height: 26px; padding: 0 10px; font-size: 12px; }
  .chip.on { border-color: var(--accent); color: var(--accent); background: var(--bg-selected); }
  .dim { color: var(--fg-muted); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
  button { white-space: nowrap; height: 30px; border-radius: var(--radius-ctl); padding: 0 14px; cursor: pointer; border: 1px solid var(--line); background: var(--bg-selected); color: var(--fg); font: inherit; transition: background var(--ease), filter var(--ease); }
  button:hover:not(:disabled) { background: var(--bg-hover); filter: brightness(1.1); }
  button:disabled { opacity: 0.45; cursor: default; }
  .ghost { background: none; border-color: transparent; color: var(--fg-muted); margin-right: auto; padding: 0 8px; }
  .ghost:hover { color: var(--fg); }
  .primary { background: var(--accent); border-color: transparent; color: var(--accent-fg); font-weight: 600; }
  .keys { margin: 6px 0 0; text-align: right; font-size: 11px; color: var(--fg-faint); }
  kbd { font-family: var(--font-mono); font-size: 11px; opacity: 0.7; }
</style>
