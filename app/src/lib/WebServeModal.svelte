<script>
  // Starts capy-web on demand (desktop only), shows the URL to open this machine in a browser and,
  // when the machine has them, exposes it through Tailscale or a Cloudflare Tunnel (D47).
  import { onMount, tick, untrack } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import { writeText } from "@/lib/clipboard.js";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { accessOptions, cloudflareSetup, effectiveMode, tunnelMessage, validHostname, validTunnelName } from "@/lib/web-access.js";
  import { qrPath } from "@/lib/qr.js";

  let { settings = {}, onSetSetting = () => {}, onClose = () => {}, onChange = () => {} } = $props();

  let info = $state(null);
  let phase = $state("starting"); // starting | running | stopped | error
  let error = $state("");
  let copied = $state("");
  let cardEl = $state();
  let detect = $state(null);
  let mode = $state("local");
  let tunnel = $state(null);
  let tunnelBusy = $state(false);
  let tunnelError = $state("");
  let detecting = $state(true);
  let showQr = $state(false);
  let showGuide = $state(false);
  // Seeded once from settings; the inputs then own the value until "Conectar" saves it.
  let cfTunnel = $state(untrack(() => settings["web.cloudflare.tunnel"] ?? ""));
  let cfHost = $state(untrack(() => settings["web.cloudflare.hostname"] ?? ""));

  const options = $derived(accessOptions(detect));
  const unavailable = $derived(options.filter((o) => !o.available && o.reason));
  const isTunnel = $derived(mode === "tailscale" || mode === "cloudflare");
  const tunnelReady = $derived(tunnel?.state === "ready" && tunnel.kind === mode);
  const unprotected = $derived(tunnelReady && tunnel.protected === false);
  const url = $derived(!info ? null : !isTunnel ? info.url : tunnelReady ? tunnel.url : null);
  const qr = $derived(showQr && url ? qrPath(url) : null);
  const problem = $derived(tunnel && tunnel.state !== "ready" ? tunnelMessage(tunnel, { tunnel: cfTunnel, hostname: cfHost }) : null);
  const cfConfigured = $derived(validTunnelName(cfTunnel) && validHostname(cfHost));
  const guide = $derived(cloudflareSetup(detect?.cloudflared, cfTunnel, cfHost));

  async function start({ tailscaleIp = false, fresh = false } = {}) {
    phase = "starting";
    error = "";
    try {
      info = await invoke("web_serve_start", { tailscaleIp, fresh });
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
    tunnel = null;
    phase = "stopped";
    onChange(false);
  }

  /** `allowOpen`: the user confirmed, in red, a Cloudflare hostname without Access. */
  async function connectTunnel(allowOpen = false) {
    tunnelBusy = true;
    tunnelError = "";
    tunnel = null;
    try {
      tunnel = await invoke("web_tunnel_start", { kind: mode, tunnelName: cfTunnel || null, hostname: cfHost || null, allowOpen });
    } catch (e) {
      tunnelError = String(e);
    } finally {
      tunnelBusy = false;
    }
  }

  /**
   * Puts capy-web and its tunnel in `next` mode. Leaving a remote mode restarts capy-web, so the
   * token that was reachable from the tailnet or the internet (or shown as a QR) stops working.
   */
  async function apply(next) {
    const leavingRemote = mode !== "local" && mode !== next && info;
    mode = next;
    tunnel = null;
    tunnelError = "";
    await invoke("web_tunnel_stop").catch(() => {});
    if (next === "tailscale-ip") return start({ tailscaleIp: true, fresh: !!leavingRemote });
    await start({ fresh: !!leavingRemote });
    if (phase !== "running") return;
    if (next === "local" || (next === "cloudflare" && !cfConfigured)) {
      showGuide = next === "cloudflare";
      return;
    }
    await connectTunnel();
  }

  function choose(next) {
    if (next === mode || tunnelBusy || phase === "starting") return;
    onSetSetting("web.access", next === "local" ? null : next);
    apply(next);
  }

  function connectCloudflare() {
    if (!cfConfigured) return;
    onSetSetting("web.cloudflare.tunnel", cfTunnel);
    onSetSetting("web.cloudflare.hostname", cfHost);
    connectTunnel();
  }

  async function copy(text, what) {
    await writeText(text).catch(() => {});
    copied = what;
    setTimeout(() => copied === what && (copied = ""), 1500);
  }

  const openLink = (link) => invoke("open_url", { url: link }).catch((e) => (error = String(e)));

  onMount(async () => {
    await tick();
    setTimeout(() => cardEl?.focus());
    const saved = settings["web.access"] ?? "local";
    const [running, current] = await Promise.all([invoke("web_serve_status").catch(() => null), invoke("web_tunnel_status").catch(() => null)]);
    const detected = invoke("web_access_detect").catch(() => ({ tailscale: null, cloudflared: null }));
    if (running) {
      info = running;
      phase = "running";
      tunnel = current;
      mode = current?.kind ?? (running.host !== "127.0.0.1" ? "tailscale-ip" : "local");
      detect = await detected;
      detecting = false;
      return;
    }
    // Loopback right away; the tunnel (or the Tailscale IP) once detection says it is there.
    if (saved !== "tailscale-ip") await start();
    detect = await detected;
    detecting = false;
    const target = effectiveMode(saved, options);
    if (target !== "local" && (phase === "running" || target === "tailscale-ip")) {
      mode = "local";
      apply(target);
    } else if (phase !== "running" && phase !== "error") {
      start();
    }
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

    <div class="modes" role="radiogroup" aria-label={t("Acceso desde otro equipo")}>
      {#each options as opt (opt.id)}
        <button role="radio" aria-checked={mode === opt.id} class:on={mode === opt.id} disabled={!opt.available || tunnelBusy} title={opt.reason ?? ""} onclick={() => choose(opt.id)}>{opt.label}</button>
      {/each}
    </div>
    {#if unavailable.length && !detecting}
      <p class="hint faint">{unavailable.map((o) => `${o.label}: ${o.reason}`).join(" · ")}</p>
    {/if}

    {#if phase === "starting"}
      <p class="hint">{t("Iniciando capy-web…")}</p>
    {:else if phase === "running" && info}
      {#if mode === "local"}
        <p class="hint">{t("capy-web está activo. Abre esta URL en un navegador de esta máquina, o desde otra con un túnel: ssh -L {port}:127.0.0.1:{port} <esta máquina>. Quien tenga la URL controla tus terminales: no la compartas.", { port: info.port })}</p>
      {:else if mode === "tailscale-ip"}
        <p class="hint">{t("HTTP sobre la IP de Tailscale: cifrado por WireGuard y solo desde tu tailnet, pero el navegador no lo trata como seguro, así que no funcionan Alt+V ni las notificaciones. Prefiere Tailscale (HTTPS).")}</p>
      {:else if tunnelBusy}
        <p class="hint">{mode === "tailscale" ? t("Iniciando tailscale serve…") : t("Conectando el túnel y comprobando Cloudflare Access…")}</p>
      {:else if tunnelReady && mode === "tailscale"}
        <p class="hint">{t("Abre esta URL desde cualquier equipo de tu tailnet (HTTPS de Tailscale). Quien tenga la URL y esté en tu tailnet controla tus terminales: no la compartas.")}</p>
      {:else if tunnelReady && !unprotected}
        <p class="hint ok">{t("Protegido con Cloudflare Access: antes de capy, Cloudflare pide iniciar sesión. Igual no compartas la URL: lleva el token.")}</p>
      {:else if unprotected}
        <p class="error">{t("Sin Cloudflare Access: cualquiera en internet llega a capy-web y solo el token lo protege. Detén el túnel en cuanto termines.")}</p>
      {/if}
      {#if detecting && mode === "local"}<p class="hint">{t("Buscando Tailscale y cloudflared…")}</p>{/if}

      {#if mode === "cloudflare" && !tunnelBusy && !tunnelReady}
        {#if !problem && !tunnelError}<p class="hint">{t("Conecta tu túnel con nombre de Cloudflare; capy muestra la URL solo si Cloudflare Access protege el dominio.")}</p>{/if}
        <div class="form">
          <label>{t("Túnel")}<input type="text" spellcheck="false" placeholder="capy" bind:value={cfTunnel} class:invalid={cfTunnel && !validTunnelName(cfTunnel)} /></label>
          <label>{t("Dominio")}<input type="text" spellcheck="false" placeholder="capy.example.com" bind:value={cfHost} class:invalid={cfHost && !validHostname(cfHost)} /></label>
          <button class="primary" disabled={!cfConfigured} onclick={connectCloudflare}>{t("Conectar")}</button>
        </div>
      {/if}

      {#if problem}
        <div class="problem">
          <p class="error">{problem.text}</p>
          {#if problem.cmd}<div class="cmd"><code>{problem.cmd}</code><button class="ghost" onclick={() => copy(problem.cmd, "problem")}>{copied === "problem" ? t("Copiado") : t("Copiar")}</button></div>{/if}
          {#if problem.link}<button class="ghost" onclick={() => openLink(problem.link)}>{t("Abrir en el navegador")}</button>{/if}
          <div class="row">
            {#if mode === "tailscale" || cfConfigured}<button class="ghost" onclick={() => connectTunnel()}>{t("Reintentar")}</button>{/if}
            {#if tunnel?.state === "unprotected"}<button class="danger" onclick={() => connectTunnel(true)}>{t("Usar igual (solo el token)")}</button>{/if}
          </div>
        </div>
      {/if}
      {#if tunnelError}
        <div class="problem">
          <p class="error">{tunnelError}</p>
          {#if mode === "tailscale" || cfConfigured}<button class="ghost" onclick={() => connectTunnel()}>{t("Reintentar")}</button>{/if}
        </div>
      {/if}

      {#if mode === "cloudflare"}
        <button class="link" onclick={() => (showGuide = !showGuide)}>{showGuide ? t("Ocultar la configuración") : t("Cómo configurar el túnel y Access")}</button>
        {#if showGuide}
          <ol class="guide">
            {#each guide as step, i (i)}
              <li class:done={step.done}>
                <div class="step">
                  <span>{step.text}</span>
                  {#if step.cmd}<div class="cmd"><code>{step.cmd}</code><button class="ghost" onclick={() => copy(step.cmd, `step${i}`)}>{copied === `step${i}` ? t("Copiado") : t("Copiar")}</button></div>{/if}
                  {#if step.link}<button class="ghost" onclick={() => openLink(step.link)}>{t("Abrir Zero Trust")}</button>{/if}
                </div>
              </li>
            {/each}
          </ol>
        {/if}
      {/if}

      {#if url}
        <code title={url}>{url}</code>
        {#if qr}
          <svg class="qr" viewBox="-4 -4 {qr.size + 8} {qr.size + 8}" role="img" aria-label={t("Código QR de la URL")}>
            <rect class="qr-bg" x="-4" y="-4" width={qr.size + 8} height={qr.size + 8} />
            <path class="qr-fg" d={qr.path} />
          </svg>
        {/if}
      {/if}
      {#if error}<p class="error">{error}</p>{/if}
      <div class="actions">
        <button class="ghost danger-text" onclick={stop}>{t("Detener")}</button>
        {#if isTunnel && (tunnelReady || tunnelBusy)}<button class="ghost" onclick={() => apply("local")}>{t("Cerrar el túnel")}</button>{/if}
        <span class="fill"></span>
        {#if url}
          <button class="ghost" class:on={showQr} aria-pressed={showQr} onclick={() => (showQr = !showQr)}>{showQr ? t("Ocultar QR") : t("Mostrar QR")}</button>
          <button class="ghost" onclick={() => copy(url, "url")}>{copied === "url" ? t("Copiada") : t("Copiar URL")}</button>
        {/if}
        <button class="primary" title={isTunnel ? t("Abre capy-web en un navegador de esta máquina") : ""} onclick={() => invoke("web_serve_open").catch((e) => (error = String(e)))}>{t("Abrir")}</button>
      </div>
    {:else if phase === "stopped"}
      <p class="hint">{t("capy-web está detenido. Se borraron las subidas de esta sesión y el estado propio del navegador; los Spaces y las terminales siguen igual.")}</p>
      <div class="actions"><button class="primary" onclick={() => apply(mode)}>{t("Iniciar")}</button></div>
    {:else}
      <p class="error">{error}</p>
      <div class="actions"><button class="primary" onclick={() => apply(mode)}>{t("Reintentar")}</button></div>
    {/if}
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgb(0 0 0 / 0.45); display: flex; align-items: center; justify-content: center; z-index: 1100; }
  .card { width: min(600px, 92vw); max-height: 90vh; overflow-y: auto; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); padding: 14px 16px; box-shadow: var(--shadow-pop); display: flex; flex-direction: column; gap: 12px; outline: none; }
  header { display: flex; align-items: center; justify-content: space-between; }
  h3 { margin: 0; font-size: 14px; font-weight: 600; color: var(--fg); }
  .icon-btn { background: none; border: 0; color: var(--fg-muted); cursor: pointer; padding: 4px; border-radius: var(--radius-ctl); transition: background var(--ease), color var(--ease); }
  .icon-btn:hover { background: var(--bg-hover); color: var(--fg); }
  .modes { display: flex; gap: 2px; padding: 2px; background: var(--bg-app); border: 1px solid var(--line); border-radius: var(--radius-ctl); }
  .modes button { flex: 1; white-space: nowrap; border: 0; background: transparent; color: var(--fg-muted); padding: 5px 8px; }
  .modes button:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  .modes button.on { background: var(--bg-selected); color: var(--fg); font-weight: 600; }
  .modes button:disabled { color: var(--fg-faint); cursor: default; }
  .hint { margin: 0; font-size: 12px; color: var(--fg-muted); line-height: 1.4; }
  .hint.ok { color: var(--success); }
  .hint.faint { color: var(--fg-faint); }
  code { font-family: var(--font-mono); font-size: 12px; color: var(--fg); background: var(--bg-app); border: 1px solid var(--line); border-radius: var(--radius-ctl); padding: 6px 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .error { margin: 0; font-size: 12px; color: var(--danger); word-break: break-word; line-height: 1.4; }
  .form { display: flex; gap: 8px; align-items: flex-end; }
  .form label { flex: 1; display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--fg-muted); }
  .form input { background: var(--bg-app); color: var(--fg); border: 1px solid var(--line); border-radius: var(--radius-ctl); padding: 5px 8px; font: inherit; font-size: 12px; outline: none; }
  .form input:focus { border-color: var(--accent); }
  .form input::placeholder { color: var(--fg-faint); }
  .form input.invalid { border-color: var(--danger); }
  .problem { display: flex; flex-direction: column; gap: 6px; align-items: flex-start; }
  .cmd { display: flex; gap: 6px; align-items: center; width: 100%; }
  .cmd code { flex: 1; }
  .problem .row { display: flex; gap: 8px; }
  .link { align-self: flex-start; background: none; border: 0; padding: 0; color: var(--accent); font-size: 12px; }
  .link:hover { text-decoration: underline; }
  .guide { margin: 0; padding-left: 18px; display: flex; flex-direction: column; gap: 8px; font-size: 12px; color: var(--fg); }
  .guide li::marker { color: var(--fg-muted); }
  .step { display: flex; flex-direction: column; gap: 4px; align-items: flex-start; }
  .guide li.done .step > span { color: var(--fg-faint); text-decoration: line-through; }
  .qr { align-self: center; width: 200px; height: 200px; border-radius: var(--radius-ctl); }
  .qr-bg { fill: var(--qr-bg); }
  .qr-fg { fill: var(--qr-fg); }
  .actions { display: flex; align-items: center; gap: 8px; justify-content: flex-end; }
  .fill { flex: 1; }
  button { padding: 6px 12px; border-radius: var(--radius-ctl); font-size: 12px; cursor: pointer; border: 1px solid var(--line); transition: background var(--ease), color var(--ease); }
  button:disabled { cursor: default; opacity: 0.6; }
  .ghost { background: transparent; color: var(--fg-muted); }
  .ghost:hover { background: var(--bg-hover); color: var(--fg); }
  .ghost.on { background: var(--bg-selected); color: var(--fg); }
  .danger-text { color: var(--danger); }
  .danger { background: transparent; color: var(--danger); border-color: var(--danger); }
  .primary { background: var(--accent); color: var(--accent-fg); border-color: var(--accent); font-weight: 600; }
</style>
