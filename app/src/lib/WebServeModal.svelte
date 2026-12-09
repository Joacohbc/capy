<script>
  // Starts capy-web on demand (desktop only) and shows the URL to open this machine in a browser.
  import { onMount, tick } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import { writeText } from "@/lib/clipboard.js";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";

  let { onClose = () => {}, onChange = () => {} } = $props();

  let info = $state(null);
  let phase = $state("starting"); // starting | running | stopped | error
  let error = $state("");
  let copied = $state(false);
  let cardEl = $state();

  async function start() {
    phase = "starting";
    error = "";
    try {
      info = await invoke("web_serve_start", {});
      phase = "running";
      onChange(true);
    } catch (e) {
      error = String(e);
      phase = "error";
    }
  }

  async function stop() {
    await invoke("web_serve_stop").catch(() => {});
    info = null;
    phase = "stopped";
    onChange(false);
  }

  async function copy() {
    if (!info) return;
    await writeText(info.url).catch(() => {});
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  onMount(async () => {
    await tick();
    setTimeout(() => cardEl?.focus());
    const running = await invoke("web_serve_status").catch(() => null);
    if (running) {
      info = running;
      phase = "running";
    } else start();
  });

  function onKeyDown(e) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    }
  }
</script>

<div class="backdrop" role="presentation" onmousedown={(e) => e.target === e.currentTarget && onClose()}>
  <div class="card" role="dialog" aria-modal="true" tabindex="-1" bind:this={cardEl} onkeydown={onKeyDown}>
    <header>
      <h3>{t("Abrir esta máquina en un navegador")}</h3>
      <button class="icon-btn" title={t("Cerrar")} onclick={onClose}><Icon name="close" size={14} /></button>
    </header>

    {#if phase === "starting"}
      <p class="hint">{t("Iniciando capy-web…")}</p>
    {:else if phase === "running" && info}
      <p class="hint">{t("capy-web está activo. Abre esta URL en un navegador de esta máquina, o desde otra con un túnel: ssh -L {port}:127.0.0.1:{port} <esta máquina>. Quien tenga la URL controla tus terminales: no la compartas.", { port: info.port })}</p>
      <code title={info.url}>{info.url}</code>
      {#if error}<p class="error">{error}</p>{/if}
      <div class="actions">
        <button class="ghost danger-text" onclick={stop}>{t("Detener")}</button>
        <span class="fill"></span>
        <button class="ghost" onclick={copy}>{copied ? t("Copiada") : t("Copiar URL")}</button>
        <button class="primary" onclick={() => invoke("web_serve_open").catch((e) => (error = String(e)))}>{t("Abrir")}</button>
      </div>
    {:else if phase === "stopped"}
      <p class="hint">{t("capy-web está detenido. Se borraron las subidas de esta sesión y el estado propio del navegador; los Spaces y las terminales siguen igual.")}</p>
      <div class="actions"><button class="primary" onclick={start}>{t("Iniciar")}</button></div>
    {:else}
      <p class="error">{error}</p>
      <div class="actions"><button class="primary" onclick={start}>{t("Reintentar")}</button></div>
    {/if}
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgb(0 0 0 / 0.45); display: flex; align-items: center; justify-content: center; z-index: 1100; }
  .card { width: min(560px, 92vw); background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); padding: 14px 16px; box-shadow: var(--shadow-pop); display: flex; flex-direction: column; gap: 12px; outline: none; }
  header { display: flex; align-items: center; justify-content: space-between; }
  h3 { margin: 0; font-size: 14px; font-weight: 600; color: var(--fg); }
  .icon-btn { background: none; border: 0; color: var(--fg-muted); cursor: pointer; padding: 4px; border-radius: var(--radius-ctl); transition: background var(--ease), color var(--ease); }
  .icon-btn:hover { background: var(--bg-hover); color: var(--fg); }
  .hint { margin: 0; font-size: 12px; color: var(--fg-muted); line-height: 1.4; }
  code { font-family: var(--font-mono); font-size: 12px; color: var(--fg); background: var(--bg-app); border: 1px solid var(--line); border-radius: var(--radius-ctl); padding: 6px 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .error { margin: 0; font-size: 12px; color: var(--danger); word-break: break-word; }
  .actions { display: flex; align-items: center; gap: 8px; justify-content: flex-end; }
  .fill { flex: 1; }
  button { padding: 6px 12px; border-radius: var(--radius-ctl); font-size: 12px; cursor: pointer; border: 1px solid var(--line); transition: background var(--ease), color var(--ease); }
  .ghost { background: transparent; color: var(--fg-muted); }
  .ghost:hover { background: var(--bg-hover); color: var(--fg); }
  .danger-text { color: var(--danger); }
  .primary { background: var(--accent); color: var(--accent-fg); border-color: var(--accent); font-weight: 600; }
</style>
