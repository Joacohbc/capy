<script>
  // The browsers that may open this machine without its token (D75), to see them and put one out.
  import { onMount } from "svelte";
  import Icon from "@/lib/Icon.svelte";
  import DeviceNotices from "@/settings/DeviceNotices.svelte";
  import { dateTime, dateTimeAgo } from "@/git/model.js";
  import { invoke } from "@/lib/ipc.js";
  import { t } from "@/lib/i18n.js";
  import { hasFeature } from "@/lib/platform.js";

  let { onConfirm } = $props();

  let devices = $state([]);
  let error = $state("");
  let isRead = $state(false);

  let reading = 0;
  async function read() {
    const turn = ++reading;
    const [found, failed] = await invoke("web_devices_list").then((list) => [list, ""], (e) => [[], String(e?.message ?? e)]);
    if (turn !== reading) return;
    [devices, error, isRead] = [found, failed, true];
  }

  const isBrowser = !hasFeature("window");

  async function change(command, args) {
    try {
      await invoke(command, args);
      await read();
    } catch (e) {
      error = String(e?.message ?? e);
    }
  }

  function revokeAll() {
    onConfirm({
      message: t("¿Revocar todos los accesos?"),
      detail: `${t("Se desconectan todos los navegadores y la URL actual deja de servir. Cada uno necesitará un QR nuevo.")}${isBrowser ? ` ${t("También este: ten a mano la máquina donde corre capy.")}` : ""}`,
      action: t("Revocar todos"),
      run: () => change("web_devices_revoke_all", {}),
    });
  }

  function revoke(device) {
    const caveat = t("Solo vuelve con un QR nuevo. Si alguien borra los datos de ese navegador y conserva la URL, entraría como uno nuevo: para evitarlo, usa «Revocar todos».");
    onConfirm({
      message: t("¿Revocar «{name}»?", { name: device.name }),
      detail: `${device.isThis ? t("Es este navegador: se cerrará ahora y tendrás que vincularlo otra vez.") : t("Se desconecta enseguida.")} ${caveat}`,
      action: t("Revocar"),
      run: () => change("web_device_revoke", { id: device.id }),
    });
  }

  onMount(read);
</script>

<svelte:window onfocus={read} />

{#if error}<p class="error" role="alert">{error}</p>{/if}
{#each devices as device (device.id)}
  <div class="device">
    <div class="text">
      <span class="name">{device.name}{#if device.isThis}<span class="this">{t("Este navegador")}</span>{/if}</span>
      <p>{device.origin}</p>
      <p>{t("Último uso: {time}", { time: dateTimeAgo(device.seen) })}</p>
      <p>{t("Vinculado: {time}", { time: dateTimeAgo(device.created) })}</p>
      <p>{device.ends * 1000 > Date.now() ? t("Vence: {time}", { time: dateTime(device.ends) }) : t("Venció: {time}", { time: dateTime(device.ends) })}</p>
    </div>
    <button onclick={() => revoke(device)} aria-label={t("Revocar «{name}»", { name: device.name })}><Icon name="close" size={13} /> {t("Revocar")}</button>
  </div>
  {#if device.isThis}<DeviceNotices {device} onChange={read} />{/if}
{/each}
{#if isRead && !error && isBrowser && !devices.some((device) => device.isThis)}<DeviceNotices device={null} onChange={read} />{/if}
{#if isRead && !error && !devices.length}<p class="empty">{t("Ninguno. Un navegador se vincula la primera vez que entra con la URL o el QR de «Abrir esta máquina en un navegador».")}</p>{/if}
{#if isRead && !error}
  <div class="device">
    <p class="text">{t("Si dudas de alguno, o de quién tiene la URL, quita todos los accesos a la vez.")}</p>
    <button onclick={revokeAll}><Icon name="close" size={13} /> {t("Revocar todos")}</button>
  </div>
{/if}

<style>
  .device { display: flex; align-items: center; gap: 12px; padding: 10px 14px; border-bottom: 1px solid var(--line); }
  .text { flex: 1; min-width: 0; }
  .name { font-weight: 600; overflow-wrap: anywhere; }
  .this { margin-left: 8px; color: var(--accent); font-size: 11px; font-weight: normal; }
  p { margin: 2px 0 0; color: var(--fg-muted); font-size: 12px; overflow-wrap: anywhere; }
  .error { color: var(--danger); }
  button { display: inline-flex; align-items: center; gap: 4px; flex-shrink: 0; min-height: 28px; padding: 0 10px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: none; color: var(--danger); font: inherit; cursor: pointer; }
  button:hover { background: var(--bg-hover); }
  button:focus-visible { outline: 1px solid var(--accent); outline-offset: 2px; }
  :global(html.web-touch) button { min-height: 40px; }
</style>
