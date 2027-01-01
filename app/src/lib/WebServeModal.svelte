<script>
  // Starts capy-web on demand (desktop only), shows the URL to open this machine in a browser and,
  // when the machine has them, exposes it through Tailscale or a Cloudflare Tunnel (D47): the
  // user's named tunnel once cloudflared is logged in (capy creates it and points the domain at
  // it), else a quick tunnel open only to the emails the user lists. That config lives in the
  // system keyring, not settings.json. With a `target` ({ port, bind, addr, name }, from the Ports
  // section) the same dialog exposes that dev port instead: no token, no capy-web to start, and
  // the own domain goes through the separate `capy-ports` tunnel (one Access app for *.<zone>).
  import { onDestroy, onMount, tick } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import { writeText } from "@/lib/clipboard.js";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { QUICK_TUNNEL_LIMITS, isSavedTunnel, accessOptions, devSubdomain, devTailscaleUrl, loopbackTarget, phoneStep, quickTunnelRequest, cloudflareFlavor, cloudflareSetup, effectiveMode, joinHostname, publicMailWildcards, splitHostname, tunnelMessage, validAllowedMail, validHostname, validTunnelName } from "@/lib/web-access.js";
  import { qrPath } from "@/lib/qr.js";

  let { settings = {}, target = null, isPhone = false, onSetSetting = () => {}, onClose = () => {}, onChange = () => {} } = $props();

  const PHONE_CODE_REFRESH_MS = 40_000;

  // A dev port instead of capy-web (fixed for the dialog's life).
  // svelte-ignore state_referenced_locally
  const port = target?.port ?? null;
  const PORTS_TUNNEL = "capy-ports";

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
  let qrCode = $state(null);
  let codeError = $state("");
  let phoneOpened = $state(false);
  let showGuide = $state(false);
  // Seeded from the keyring; the inputs then own the value until "Conectar" saves it back.
  let cfTunnel = $state(port ? PORTS_TUNNEL : "capy");
  let cfSub = $state(port ? devSubdomain(port) : "capy");
  let cfZone = $state("");
  let cfHostTyped = $state(""); // the whole hostname, when the login's zones could not be read
  let cfMail = $state("");
  let savedHost = null;
  let cfChoice = $state("named"); // with cloudflared logged in: named | quick
  let keyringError = $state("");

  const options = $derived(accessOptions(detect));
  const byId = $derived(Object.fromEntries(options.map((o) => [o.id, o])));
  // Tailscale is one tab; HTTPS (serve) or its IP is picked inside it.
  const tabs = $derived([
    byId.local,
    { ...byId.tailscale, available: byId.tailscale.available || byId["tailscale-ip"].available, reason: byId.tailscale.available || byId["tailscale-ip"].available ? null : byId.tailscale.reason },
    byId.cloudflare,
  ]);
  const tabOf = (m) => (m === "tailscale-ip" ? "tailscale" : m);
  const unavailable = $derived(options.filter((o) => !o.available && o.reason));
  const isTunnel = $derived(mode === "tailscale" || mode === "cloudflare");
  // named | quick | update (cloudflared too old for a protected quick tunnel)
  const cfFlavor = $derived(cloudflareFlavor(detect?.cloudflared));
  const quickAvailable = $derived(!!detect?.cloudflared?.quickProtect);
  const quick = $derived(mode === "cloudflare" && (cfFlavor === "quick" || (cfFlavor === "named" && cfChoice === "quick" && quickAvailable)));
  const tunnelKind = $derived(quick ? "cloudflare-quick" : mode);
  const tunnelReady = $derived(tunnel?.state === "ready" && tunnel.kind === tunnelKind);
  const unprotected = $derived(tunnelReady && tunnel.protected === false);
  // capy-web listens on the Tailscale IP (that mode is up). For a dev port: where it listens.
  const devIpUrl = $derived(port ? devTailscaleUrl(target, detect?.tailscale?.ipv4) : null);
  const ipLive = $derived(!port && !!info && info.host !== "127.0.0.1");
  // Something reachable from outside this machine is up, whichever tab is selected.
  const remoteLive = $derived(ipLive || tunnel?.state === "ready");
  // Only the URL of the medium that is up in the selected tab: picking a tab connects nothing.
  const url = $derived(!info ? null : mode === "local" ? (ipLive ? null : info.url) : mode === "tailscale-ip" ? (port ? devIpUrl : ipLive ? info.url : null) : tunnelReady ? tunnel.url : null);
  // Cloudflare's sign-in drops the URL's #token, so the token is also given on its own.
  const token = $derived(!port && mode === "cloudflare" && tunnelReady && url ? (url.split("#token=")[1] ?? null) : null);
  const qrTarget = $derived(port ? url : qrCode && qrCode.mode === mode && qrCode.address === url ? qrCode.url : null);
  const qr = $derived(showQr && qrTarget ? qrPath(qrTarget) : null);
  const zones = $derived(detect?.cloudflared?.zones ?? []);
  const cfHost = $derived(zones.length ? joinHostname(cfSub, cfZone) : validHostname(cfHostTyped.trim().toLowerCase()) ? cfHostTyped.trim().toLowerCase() : null);
  const problem = $derived(tunnel && tunnel.state !== "ready" ? tunnelMessage(tunnel, { tunnel: cfTunnel, hostname: cfHost, quick }) : null);
  const quickRequest = $derived(quickTunnelRequest(cfMail));
  const cfConfigured = $derived(quick ? !!quickRequest : cfFlavor === "named" && validTunnelName(cfTunnel) && !!cfHost);
  const guide = $derived(cloudflareSetup(detect?.cloudflared, cfHost));
  let settingUp = $state(false);

  $effect(() => {
    if (!showQr || port || !url) {
      qrCode = null;
      codeError = "";
      return;
    }
    let cancelled = false;
    const medium = mode;
    const address = url;
    qrCode = null;
    codeError = "";
    const ask = async () => {
      try {
        const next = await invoke("web_serve_code");
        if (cancelled) return;
        if (new URL(next.url).origin !== new URL(address).origin) throw new Error(t("La dirección cambió. Cierra este diálogo y ábrelo otra vez."));
        qrCode = { mode: medium, address, url: next.url };
        codeError = "";
      } catch (e) {
        if (cancelled) return;
        qrCode = null;
        codeError = String(e);
      }
    };
    ask();
    const timer = setInterval(ask, PHONE_CODE_REFRESH_MS);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  });

  $effect(() => {
    if (!isPhone || phoneOpened || mode === "local" || !url) return;
    phoneOpened = true;
    showQr = true;
  });

  // Somebody can revoke all from a browser while this is open: the URL is another then.
  const URL_CHECK_MS = 3_000;
  $effect(() => {
    if (port || phase !== "running") return;
    const timer = setInterval(async () => {
      const [now, current] = await Promise.all([invoke("web_serve_status"), invoke("web_tunnel_status")]).catch(() => []);
      if (!isOpen || tunnelBusy || settingUp || phase !== "running" || now?.port !== info?.port) return;
      if (now.url !== info.url) info = now;
      if (tunnel?.state === "ready" && current?.state === "ready" && current.url !== tunnel.url) tunnel = current;
    }, URL_CHECK_MS);
    return () => clearInterval(timer);
  });

  async function start({ tailscaleIp = false, fresh = false } = {}) {
    if (port) return;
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
  /** What is on the screen now: what the user changes while it connects is for the next time. */
  const chosenTunnel = () => {
    const q = quick ? quickRequest : null;
    return { kind: tunnelKind, hostname: cfHost || null, allowedMail: q?.allowedMail ?? null, allowOpen: Boolean(q?.allowOpen), tunnelName: cfTunnel || null };
  };

  async function connectTunnel(allowOpen = false, chosen = chosenTunnel()) {
    if (tunnelBusy || settingUp) return;
    tunnelBusy = true;
    tunnelError = "";
    tunnel = null;
    try {
      const { tunnelName, ...args } = { ...chosen, allowOpen: chosen.allowOpen || allowOpen };
      tunnel = port ? await invoke("port_expose_start", { port, v6: !!loopbackTarget(target)?.v6, ...args }) : await invoke("web_tunnel_start", { ...args, tunnelName });
    } catch (e) {
      tunnelError = String(e);
    } finally {
      tunnelBusy = false;
    }
  }

  /**
   * Back to loopback only: stops the tunnel and restarts capy-web, so the token that was
   * reachable from the tailnet or the internet (or shown as a QR) stops working.
   */
  async function disconnect() {
    tunnel = null;
    tunnelError = "";
    if (port) return invoke("port_expose_stop", { port }).catch((e) => (tunnelError = String(e)));
    await invoke("web_tunnel_stop").catch(() => {});
    await start({ fresh: true });
  }

  /**
   * Selects a tab. Nothing is exposed until "Conectar"; leaving a tab whose medium is up closes
   * it first, so only one medium is ever reachable.
   */
  async function choose(next) {
    if (next === mode || tunnelBusy || settingUp || phase === "starting") return;
    if (!port) onSetSetting("web.access", next === "local" ? null : next);
    const wasLive = remoteLive;
    mode = next;
    tunnel = null;
    tunnelError = "";
    showGuide = false;
    if (wasLive) await disconnect();
    // A `cloudflared tunnel login` done with the dialog open shows up without reopening it.
    if (next === "cloudflare") await redetect();
  }

  /** Own domain or quick tunnel, with cloudflared logged in; leaving a live one closes it. */
  async function chooseCf(next) {
    if (next === cfChoice || tunnelBusy || settingUp) return;
    const wasLive = remoteLive;
    cfChoice = next;
    tunnel = null;
    tunnelError = "";
    if (wasLive) await disconnect();
  }

  /** Detects Tailscale and cloudflared again (after a login in a terminal, an install). */
  async function redetect() {
    detecting = true;
    detect = await invoke("web_access_detect").catch(() => detect);
    detecting = false;
    seedHost();
  }

  /** Splits the saved hostname over the login's zones (or proposes capy.<first zone>). */
  function seedHost() {
    if (!zones.length) {
      if (!cfHostTyped && savedHost) cfHostTyped = savedHost;
      return;
    }
    if (cfZone && zones.includes(cfZone)) return;
    // A dev port keeps its dev-<port> label; only the zone is picked.
    if (port) return void (cfZone = splitHostname(null, zones, devSubdomain(port)).zone);
    ({ sub: cfSub, zone: cfZone } = splitHostname(savedHost, zones));
  }

  /** Keeps the Cloudflare config, encrypted at rest by the keyring; a failure only warns. */
  async function saveConfig() {
    // The keyring holds capy-web's config; a dev port's hostname is derived from the port.
    if (port) return;
    const config = { tunnel: quick ? null : cfTunnel, hostname: quick ? null : cfHost, allowedMail: validAllowedMail(cfMail) ? cfMail.trim() : null, quick: cfFlavor === "named" && quick };
    const old = await invoke("web_cloudflare_config_get").catch(() => ({}));
    if (quick) Object.assign(config, { tunnel: old?.tunnel ?? null, hostname: old?.hostname ?? null });
    keyringError = "";
    await invoke("web_cloudflare_config_set", { config }).catch((e) => (keyringError = String(e)));
    if (!quick) savedHost = cfHost;
  }

  /** "Conectar" in the Tailscale tabs (Cloudflare's goes through its form). */
  function connect() {
    if (mode === "tailscale-ip") return start({ tailscaleIp: true });
    if (mode === "tailscale") return connectTunnel();
  }

  /**
   * Quick tunnel: opens it. Named tunnel: creates it if the account does not have it, points the
   * hostname at it (never over an existing record) and connects; the URL shows only once Access
   * protects the hostname.
   */
  async function connectCloudflare() {
    if (!cfConfigured || tunnelBusy || settingUp) return;
    const [chosen, isNamed] = [chosenTunnel(), !quick];
    settingUp = true;
    try {
      await saveConfig();
      if (isNamed) {
        tunnel = null;
        tunnelError = "";
        await invoke("web_cloudflare_setup", { tunnelName: chosen.tunnelName, hostname: chosen.hostname });
      }
    } catch (e) {
      tunnelError = String(e);
      return;
    } finally {
      settingUp = false;
    }
    // Closed or stopped while it was getting ready.
    if (isOpen && (port || phase === "running")) await connectTunnel(false, chosen);
  }

  async function copy(text, what) {
    await writeText(text).catch(() => {});
    copied = what;
    setTimeout(() => copied === what && (copied = ""), 1500);
  }

  const ACCESS_DASHBOARD = "https://one.dash.cloudflare.com/";
  const openLink = (link) => invoke("open_url", { url: link }).catch((e) => (error = String(e)));

  /** A dev port: loopback is up already; the tunnel that exposes it now, if any, is shown. */
  async function mountPort() {
    info = { url: `http://localhost:${port}`, port, host: "127.0.0.1" };
    phase = "running";
    const [exposed, detected] = await Promise.all([invoke("port_expose_list").catch(() => []), invoke("web_access_detect").catch(() => ({ tailscale: null, cloudflared: null }))]);
    detect = detected;
    detecting = false;
    seedHost();
    const current = exposed.find((e) => e.port === port);
    if (current) {
      tunnel = { state: "ready", ...current };
      mode = current.kind === "cloudflare-quick" ? "cloudflare" : current.kind;
      cfChoice = current.kind === "cloudflare-quick" ? "quick" : "named";
    }
    invoke("web_cloudflare_config_get").then((c) => (cfMail = c?.allowedMail || cfMail)).catch(() => {});
  }

  let isOpen = true;
  let savedCloudflare = null;
  onDestroy(() => (isOpen = false));

  async function startPhone(saved) {
    // Closed or stopped while it was looking.
    if (!isOpen || phase !== "running") return;
    if (!remoteLive) mode = effectiveMode(saved, options);
    const step = phoneStep({
      mode,
      isLive: remoteLive,
      isAvailable: !!byId[mode]?.available,
      // The fields also have values that nobody chose: a tunnel is only made again, never for the first time.
      isConfigured: cfConfigured && isSavedTunnel(savedCloudflare, { isQuick: quick, isOnlyKind: cfFlavor === "quick", tunnel: cfTunnel, hostname: cfHost, mail: cfMail }),
      isPublic: quick ? !!quickRequest?.allowOpen : false,
    });
    if (step !== "connect") return;
    if (mode === "cloudflare") await connectCloudflare();
    else await connect();
  }

  onMount(async () => {
    await tick();
    setTimeout(() => cardEl?.focus());
    if (port) return mountPort();
    const saved = settings["web.access"] ?? "local";
    const [running, current] = await Promise.all([invoke("web_serve_status").catch(() => null), invoke("web_tunnel_status").catch(() => null)]);
    const detected = invoke("web_access_detect").catch(() => ({ tailscale: null, cloudflared: null }));
    const config = invoke("web_cloudflare_config_get")
      .then((c) => {
        cfTunnel = c?.tunnel || cfTunnel;
        cfMail = c?.allowedMail || cfMail;
        savedHost = c?.hostname ?? null;
        if (c?.quick && !current) cfChoice = "quick";
        seedHost();
        return c;
      })
      .catch((e) => {
        keyringError = String(e);
        return null;
      });
    // Both before the tabs can be used: what comes later would change what the user chose.
    const ready = async () => ([detect, savedCloudflare] = await Promise.all([detected, isPhone && saved === "cloudflare" ? config : null]));
    if (running) {
      info = running;
      phase = "running";
      tunnel = current;
      mode = current?.kind === "cloudflare-quick" ? "cloudflare" : current?.kind ?? (running.host !== "127.0.0.1" ? "tailscale-ip" : "local");
      if (current?.kind === "cloudflare-quick") cfChoice = "quick";
      else if (current?.kind === "cloudflare") cfChoice = "named";
      await ready();
      detecting = false;
      seedHost();
      if (isPhone) await startPhone(saved);
      return;
    }
    // Loopback only; the saved tab is selected once detection says it is there, but nothing
    // remote starts until "Conectar".
    await start();
    await ready();
    detecting = false;
    seedHost();
    mode = effectiveMode(saved, options);
    if (isPhone) await startPhone(saved);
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
      <h3>{port ? t("Exponer el puerto {port}", { port }) : t("Abrir esta máquina en un navegador")}{#if target?.name}<span class="sub-title">{target.name}</span>{/if}</h3>
      <button class="icon-btn" title={t("Cerrar")} onclick={onClose}><Icon name="close" size={14} /></button>
    </header>

    <div class="modes" role="radiogroup" aria-label={t("Acceso desde otro equipo")}>
      {#each tabs as opt (opt.id)}
        <button role="radio" aria-checked={tabOf(mode) === opt.id} class:on={tabOf(mode) === opt.id} disabled={!opt.available || tunnelBusy || settingUp} title={opt.reason ?? ""} onclick={() => tabOf(mode) !== opt.id && choose(opt.id === "tailscale" ? (byId.tailscale.available ? "tailscale" : "tailscale-ip") : opt.id)}>{opt.label}</button>
      {/each}
    </div>
    {#if tabOf(mode) === "tailscale"}
      <div class="modes sub" role="radiogroup" aria-label="Tailscale">
        {#each [byId.tailscale, byId["tailscale-ip"]] as opt (opt.id)}
          <button role="radio" aria-checked={mode === opt.id} class:on={mode === opt.id} disabled={!opt.available || tunnelBusy || settingUp} title={opt.reason ?? ""} onclick={() => choose(opt.id)}>{opt.id === "tailscale" ? t("HTTPS (tailscale serve)") : t("IP de Tailscale (HTTP)")}</button>
        {/each}
      </div>
    {/if}
    {#if mode === "cloudflare" && cfFlavor === "named"}
      <div class="modes sub" role="radiogroup" aria-label="Cloudflare">
        <button role="radio" aria-checked={!quick} class:on={!quick} disabled={tunnelBusy || settingUp} onclick={() => chooseCf("named")}>{t("Dominio propio (Access)")}</button>
        <button role="radio" aria-checked={quick} class:on={quick} disabled={!quickAvailable || tunnelBusy || settingUp} title={quickAvailable ? "" : t("Esta versión de cloudflared no protege los túneles rápidos por correo (2026.9.2 o posterior).")} onclick={() => chooseCf("quick")}>{t("Túnel rápido (experimental)")}</button>
      </div>
    {/if}
    {#if unavailable.length && !detecting}
      <div class="unavailable">
        {#each unavailable.filter((o, i, all) => all.findIndex((x) => x.reason === o.reason) === i) as o (o.id)}
          <span class="hint faint">{o.reason}</span>
          {#if o.install}<button class="link" onclick={() => openLink(o.install)}>{t("Cómo instalarlo")}</button>{/if}
        {/each}
      </div>
    {/if}

    {#if phase === "starting"}
      <p class="hint">{t("Iniciando capy-web…")}</p>
    {:else if phase === "running" && info}
      {#if isPhone && mode === "local"}
        <p class="hint">{t("Para conectar un teléfono, elige Tailscale o Cloudflare.")}</p>
      {/if}
      {#if mode === "local" && port}
        <p class="hint">{t("Solo en esta máquina. Desde otra, con un túnel: ssh -L {port}:127.0.0.1:{port} <esta máquina>, o exponlo con Tailscale o Cloudflare.", { port })}</p>
      {:else if mode === "tailscale-ip" && port}
        <p class={devIpUrl ? "hint" : "warn"}>{devIpUrl ? t("HTTP sobre la IP de Tailscale, solo desde tu tailnet: el servidor ya escucha en esa interfaz.") : t("El servidor escucha solo en localhost, así que la IP de Tailscale no llega. Arráncalo escuchando en todas las interfaces (por ejemplo --host 0.0.0.0) o usa Tailscale HTTPS.")}</p>
      {:else if mode === "local"}
        <p class="hint">{t("capy-web está activo. Abre esta URL en un navegador de esta máquina, o desde otra con un túnel: ssh -L {port}:127.0.0.1:{port} <esta máquina>. Quien tenga la URL controla tus terminales: no la compartas.", { port: info.port })}</p>
      {:else if mode === "tailscale-ip"}
        <p class="hint">{t("HTTP sobre la IP de Tailscale: cifrado por WireGuard y solo desde tu tailnet, pero el navegador no lo trata como seguro, así que no funcionan Alt+V ni las notificaciones. Prefiere Tailscale (HTTPS).")}</p>
      {:else if settingUp}
        <p class="hint">{quick ? t("Creando el túnel rápido…") : t("Creando el túnel {name} y apuntando {host}…", { name: cfTunnel, host: cfHost })}</p>
      {:else if tunnelBusy}
        <p class="hint">{mode === "tailscale" ? t("Iniciando tailscale serve…") : quick ? (quickRequest?.allowOpen ? t("Creando el túnel rápido…") : t("Creando el túnel rápido y comprobando que pida el código por correo…")) : t("Conectando el túnel y comprobando Cloudflare Access…")}</p>
      {:else if mode === "tailscale" && !tunnelReady && !tunnel && !tunnelError}
        <p class="hint">{port ? t("Publica el puerto con HTTPS solo dentro de tu tailnet (tailscale serve). Nada se expone hasta que pulses Conectar.") : t("Publica capy-web con HTTPS solo dentro de tu tailnet (tailscale serve). Nada se expone hasta que pulses Conectar.")}</p>
      {:else if tunnelReady && mode === "tailscale"}
        <p class="hint">{port ? t("Abre esta URL desde cualquier equipo de tu tailnet (HTTPS de Tailscale).") : t("Abre esta URL desde cualquier equipo de tu tailnet (HTTPS de Tailscale). Quien tenga la URL y esté en tu tailnet controla tus terminales: no la compartas.")}</p>
      {:else if tunnelReady && quick && unprotected}
        <p class="error">{port ? t("Túnel público: cualquiera con la URL ve este servidor. Ciérralo en cuanto termines.") : t("Túnel público: cualquiera con la URL llega a capy-web y solo el token lo protege. Ciérralo en cuanto termines.")}</p>
      {:else if tunnelReady && quick}
        <p class="hint ok">{port ? t("Protegido por correo: Cloudflare envía un código de un solo uso y solo deja entrar a los correos permitidos.") : t("Protegido por correo: antes de capy, Cloudflare envía un código de un solo uso y solo deja entrar a los correos permitidos. La URL cambia cada vez que se abre el túnel; igual no la compartas: lleva el token.")}</p>
      {:else if tunnelReady && !unprotected}
        <p class="hint ok">{port ? t("Protegido con Cloudflare Access: Cloudflare pide iniciar sesión antes de llegar al servidor.") : t("Protegido con Cloudflare Access: antes de capy, Cloudflare pide iniciar sesión. Igual no compartas la URL: lleva el token.")}</p>
      {:else if unprotected}
        <p class="error">{port ? t("Sin Cloudflare Access: cualquiera en internet ve este servidor. Cierra el túnel en cuanto termines.") : t("Sin Cloudflare Access: cualquiera en internet llega a capy-web y solo el token lo protege. Detén el túnel en cuanto termines.")}</p>
      {/if}
      {#if (mode === "tailscale" || (mode === "tailscale-ip" && !port)) && !tunnelBusy && !tunnelReady && !(mode === "tailscale-ip" && ipLive) && !problem && !tunnelError}
        <div class="row-end"><button class="primary" onclick={connect}>{t("Conectar")}</button></div>
      {/if}
      {#if detecting && mode === "local"}<p class="hint">{t("Buscando Tailscale y cloudflared…")}</p>{/if}

      {#if port && tunnelReady && mode !== "local"}
        <p class="hint faint">{t("Si el servidor rechaza el dominio (en Vite, server.allowedHosts), agrégalo en su configuración.")}</p>
      {/if}
      {#if !port && mode === "cloudflare" && tunnelReady && !unprotected}
        <p class="hint">{t("Al volver del inicio de sesión, Cloudflare descarta lo que sigue a # en la dirección: pulsa «Escanear QR» en la página que se abre, o pega el token.")}</p>
      {/if}
      {#if mode === "cloudflare" && !tunnelBusy && !settingUp && !tunnelReady && quick}
        {#if !problem && !tunnelError}<p class="hint">{cfFlavor === "quick" ? t("cloudflared no tiene sesión iniciada: capy abre un túnel rápido en trycloudflare.com, sin cuenta. Cloudflare pide un código enviado por correo y solo deja entrar a estas direcciones.") : t("Túnel rápido en trycloudflare.com, sin tocar tu dominio ni Access. Cloudflare pide un código enviado por correo y solo deja entrar a estas direcciones.")}</p>{/if}
        <div class="form">
          <label>{t("Correos permitidos (opcional)")}<input type="text" spellcheck="false" placeholder="alice@example.com, *@example.com" bind:value={cfMail} class:invalid={cfMail.trim() && !validAllowedMail(cfMail)} /></label>
          {#if quickRequest?.allowOpen}
            <button class="danger" onclick={connectCloudflare}>{port ? t("Conectar sin correo (público)") : t("Conectar sin correo (solo el token)")}</button>
          {:else}
            <button class="primary" disabled={!cfConfigured} onclick={connectCloudflare}>{t("Conectar")}</button>
          {/if}
        </div>
        {#if quickRequest?.allowOpen}
          <p class="error">{port ? t("Sin correos el túnel es público: cualquiera con la URL ve este servidor.") : t("Sin correos el túnel es público: cualquiera con la URL llega a capy-web y solo el token lo protege.")}</p>
        {:else}
          <p class="warn">{t("Experimental: hoy Cloudflare corta la sesión por correo a los pocos segundos, así que recargar o reconectar vuelve a pedir el código. Para uso continuo, usa un dominio propio con Access o deja los correos vacíos.")}</p>
        {/if}
        {#if publicMailWildcards(cfMail).length}
          <p class="error">{t("{list} deja entrar a cualquiera con una cuenta de ese proveedor: es casi público. Usa direcciones concretas.", { list: publicMailWildcards(cfMail).join(", ") })}</p>
        {/if}
        <details class="limits">
          <summary>{t("Limitaciones del túnel rápido")}</summary>
          <ul>
            {#each QUICK_TUNNEL_LIMITS() as limit (limit)}<li>{limit}</li>{/each}
          </ul>
        </details>
      {:else if mode === "cloudflare" && !tunnelBusy && !tunnelReady && cfFlavor === "update"}
        {@const msg = tunnelMessage({ state: "needsUpdate" })}
        <div class="problem">
          <p class="error">{msg.text}</p>
          <button class="ghost" onclick={() => openLink(msg.link)}>{t("Cómo instalarlo")}</button>
        </div>
      {:else if mode === "cloudflare" && !tunnelBusy && !settingUp && !tunnelReady}
        {#if !problem && !tunnelError}<p class="hint">{port ? t("capy suma el dominio al túnel capy-ports (aparte del de capy-web), apunta el DNS y lo conecta. Muestra la URL solo si Cloudflare Access protege el dominio.") : t("cloudflared tiene sesión iniciada: capy crea el túnel si falta, apunta el dominio y lo conecta. Muestra la URL solo si Cloudflare Access protege el dominio.")}</p>{/if}
        <div class="form">
          {#if zones.length}
            <label class="grow">{t("Dominio")}
              <span class="host">
                <input type="text" spellcheck="false" placeholder="capy" bind:value={cfSub} class:invalid={!cfHost} />
                <span class="dot">.</span>
                <select bind:value={cfZone}>{#each zones as z (z)}<option value={z}>{z}</option>{/each}</select>
              </span>
            </label>
          {:else}
            <label class="grow">{t("Dominio")}<input type="text" spellcheck="false" placeholder="capy.example.com" bind:value={cfHostTyped} class:invalid={cfHostTyped && !cfHost} /></label>
          {/if}
          {#if !port}<label class="narrow">{t("Túnel")}<input type="text" spellcheck="false" placeholder="capy" bind:value={cfTunnel} class:invalid={cfTunnel && !validTunnelName(cfTunnel)} /></label>{/if}
          <button class="primary" disabled={!cfConfigured} onclick={connectCloudflare}>{t("Conectar")}</button>
        </div>
        {#if !zones.length && !detecting}<p class="hint faint">{t("No se pudieron leer tus zonas de Cloudflare: escribe el dominio completo, que debe estar en la zona que elegiste al iniciar sesión.")}</p>{/if}
        <p class="hint faint">{port ? t("Una sola vez: en Zero Trust, crea una aplicación de Access para *.{zone} con una política que solo te deje entrar a ti; cubre todos los puertos.", { zone: cfZone || "example.com" }) : t("Falta un paso que capy no puede hacer por ti: en Zero Trust, una aplicación de Access para el dominio con una política que solo te deje entrar a ti.")} <button class="link inline" onclick={() => openLink(ACCESS_DASHBOARD)}>{t("Abrir Zero Trust")}</button></p>
      {/if}

      {#if problem && !settingUp}
        <div class="problem">
          <p class="error">{problem.text}</p>
          {#if problem.cmd}<div class="cmd"><code>{problem.cmd}</code><button class="ghost" onclick={() => copy(problem.cmd, "problem")}>{copied === "problem" ? t("Copiado") : t("Copiar")}</button></div>{/if}
          {#if problem.link}<button class="ghost" onclick={() => openLink(problem.link)}>{tunnel?.state === "needsUpdate" ? t("Cómo instalarlo") : tunnel?.state === "unprotected" ? t("Abrir Zero Trust") : t("Abrir en el navegador")}</button>{/if}
          <div class="row">
            {#if mode === "tailscale" || (cfConfigured && !(quick && quickRequest?.allowOpen))}<button class="ghost" onclick={() => connectTunnel()}>{t("Reintentar")}</button>{/if}
            {#if tunnel?.state === "unprotected" && !quick}<button class="danger" onclick={() => connectTunnel(true)}>{port ? t("Usar igual (público)") : t("Usar igual (solo el token)")}</button>{/if}
          </div>
        </div>
      {/if}
      {#if tunnelError && !settingUp}
        <div class="problem">
          <p class="error">{tunnelError}</p>
          {#if mode === "tailscale" || (cfConfigured && !(quick && quickRequest?.allowOpen))}<button class="ghost" onclick={() => connectTunnel()}>{t("Reintentar")}</button>{/if}
        </div>
      {/if}

      {#if mode === "cloudflare" && cfFlavor !== "named" && !tunnelReady && !tunnelBusy}
        <button class="link" onclick={() => (showGuide = !showGuide)}>{showGuide ? t("Ocultar la configuración") : t("Usar un dominio propio (túnel con nombre y Access)")}</button>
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
          <div class="row-end"><button class="ghost" disabled={detecting} onclick={redetect}>{detecting ? t("Comprobando…") : t("Comprobar de nuevo")}</button></div>
        {/if}
      {/if}
      {#if keyringError}<p class="hint faint">{t("No se pudo usar el llavero del sistema; la configuración de Cloudflare no se guardó:")} {keyringError}</p>{/if}

      {#if url}
        <div class="cmd">
          <code title={url}>{url}</code>
          <button class="ghost" onclick={() => copy(url, "url")}>{copied === "url" ? t("Copiada") : t("Copiar URL")}</button>
          <button class="ghost qr-btn" class:on={showQr} aria-pressed={showQr} title={showQr ? t("Ocultar QR") : t("Mostrar QR")} aria-label={showQr ? t("Ocultar QR") : t("Mostrar QR")} onclick={() => (showQr = !showQr)}><Icon name="qr" size={14} /></button>
        </div>
        {#if token}
          <div class="cmd token">
            <span class="hint">{t("Token")}</span>
            <code>{token}</code>
            <button class="ghost" onclick={() => copy(token, "token")}>{copied === "token" ? t("Copiado") : t("Copiar token")}</button>
          </div>
        {/if}
        {#if qr}
          <svg class="qr" viewBox="-4 -4 {qr.size + 8} {qr.size + 8}" role="img" aria-label={t("Código QR de la URL")}>
            <rect class="qr-bg" x="-4" y="-4" width={qr.size + 8} height={qr.size + 8} />
            <path class="qr-fg" d={qr.path} />
          </svg>
          {#if !port}<button class="ghost" title={t("Sirve una vez y dura un minuto. También para un navegador revocado.")} onclick={() => copy(qrTarget, "code")}>{copied === "code" ? t("Copiado") : t("Copiar enlace de un solo uso")}</button>{/if}
          {#if !port}<p class="hint">{t("Sirve una vez y cambia cada 40 segundos.")}</p>{/if}
        {/if}
        {#if showQr && codeError}<p class="error">{codeError}</p>{/if}
      {/if}
      {#if error}<p class="error">{error}</p>{/if}
      <div class="actions">
        {#if !port}<button class="ghost danger-text" onclick={stop}>{t("Detener")}</button>{/if}
        {#if remoteLive || tunnelBusy}<button class="ghost" onclick={disconnect}>{t("Cerrar el túnel")}</button>{/if}
        <span class="fill"></span>
        {#if port}
          <button class="primary" disabled={!url} onclick={() => url && openLink(url)}>{t("Abrir")}</button>
        {:else}
          <button class="primary" title={isTunnel ? t("Abre capy-web en un navegador de esta máquina") : ""} onclick={() => invoke("web_serve_open").catch((e) => (error = String(e)))}>{t("Abrir")}</button>
        {/if}
      </div>
    {:else if phase === "stopped"}
      <p class="hint">{t("capy-web está detenido. Se borraron las subidas de esta sesión y el estado propio del navegador; los Spaces y las terminales siguen igual.")}</p>
      <div class="actions"><button class="primary" onclick={() => start()}>{t("Iniciar")}</button></div>
    {:else}
      <p class="error">{error}</p>
      <div class="actions"><button class="primary" onclick={() => start()}>{t("Reintentar")}</button></div>
    {/if}
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgb(0 0 0 / 0.45); display: flex; align-items: center; justify-content: center; z-index: 1100; }
  .card { width: min(600px, 92vw); max-height: 90vh; overflow-y: auto; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); padding: 14px 16px; box-shadow: var(--shadow-pop); display: flex; flex-direction: column; gap: 12px; outline: none; }
  header { display: flex; align-items: center; justify-content: space-between; }
  h3 { margin: 0; font-size: 14px; font-weight: 600; color: var(--fg); }
  .sub-title { margin-left: 8px; font-weight: 400; color: var(--fg-muted); font-size: 12px; }
  .icon-btn { background: none; border: 0; color: var(--fg-muted); cursor: pointer; padding: 4px; border-radius: var(--radius-ctl); transition: background var(--ease), color var(--ease); }
  .icon-btn:hover { background: var(--bg-hover); color: var(--fg); }
  .modes { display: flex; gap: 2px; padding: 2px; background: var(--bg-app); border: 1px solid var(--line); border-radius: var(--radius-ctl); }
  .modes button { flex: 1; white-space: nowrap; border: 0; background: transparent; color: var(--fg-muted); padding: 5px 8px; }
  .modes button:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  .modes button.on { background: var(--bg-selected); color: var(--fg); font-weight: 600; }
  .modes button:disabled { color: var(--fg-faint); cursor: default; }
  .hint { margin: 0; font-size: 12px; color: var(--fg-muted); line-height: 1.4; }
  .hint.ok { color: var(--success); }
  .warn { margin: 0; font-size: 12px; color: var(--warning); line-height: 1.4; }
  .hint.faint { color: var(--fg-faint); }
  .modes.sub { align-self: flex-start; margin-top: -6px; }
  .modes.sub button { flex: none; }
  .unavailable { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 8px; margin-top: -6px; }
  code { font-family: var(--font-mono); font-size: 12px; color: var(--fg); background: var(--bg-app); border: 1px solid var(--line); border-radius: var(--radius-ctl); padding: 6px 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .error { margin: 0; font-size: 12px; color: var(--danger); word-break: break-word; line-height: 1.4; }
  .form { display: flex; gap: 8px; align-items: flex-end; }
  .form label.grow { flex: 2; }
  .form label.narrow { flex: 0 0 90px; }
  .host { display: flex; align-items: center; gap: 2px; }
  .host input { flex: 1; min-width: 60px; }
  .host .dot { color: var(--fg-muted); }
  .form select { background: var(--bg-app); color: var(--fg); border: 1px solid var(--line); border-radius: var(--radius-ctl); padding: 4px 6px; font: inherit; font-size: 12px; outline: none; max-width: 55%; }
  .form select:focus { border-color: var(--accent); }
  .link.inline { display: inline; }
  .limits { font-size: 12px; color: var(--fg-muted); }
  .limits summary { cursor: pointer; color: var(--accent); }
  .limits ul { margin: 6px 0 0; padding-left: 18px; display: flex; flex-direction: column; gap: 3px; line-height: 1.4; }
  .form label { flex: 1; display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--fg-muted); }
  .form input { background: var(--bg-app); color: var(--fg); border: 1px solid var(--line); border-radius: var(--radius-ctl); padding: 5px 8px; font: inherit; font-size: 12px; outline: none; }
  .form input:focus { border-color: var(--accent); }
  .form input::placeholder { color: var(--fg-faint); }
  .form input.invalid { border-color: var(--danger); }
  .problem { display: flex; flex-direction: column; gap: 6px; align-items: flex-start; }
  .cmd { display: flex; gap: 6px; align-items: center; width: 100%; }
  .cmd code { flex: 1; }
  .cmd.token code { min-width: 0; }
  .qr-btn { padding: 4px 6px; display: inline-flex; align-items: center; }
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
  .row-end { display: flex; justify-content: flex-end; }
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
