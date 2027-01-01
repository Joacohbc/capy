<script>
  // Editor of `webPanels.list` in the settings panel: one row per saved web panel.
  import Combo from "@/lib/Combo.svelte";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { onMount } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import { hasFeature } from "@/lib/platform.js";
  import { panelRow, profileFrom, profileKey, profileOptions, rowLines } from "@/browser/webPanels.js";

  let { lines, onChange } = $props();

  let rows = $state([]);
  let own = $state([]);
  let user = $state([]);
  onMount(async () => {
    const list = (command, feature) => (hasFeature(feature) ? invoke(command).catch(() => []) : []);
    [own, user] = await Promise.all([list("browser_list", "webPanels"), list("web_browsers", "desktopApps")]);
  });

  /** The list these rows show, to notice a change made elsewhere. */
  let shown = null;

  $effect(() => {
    const json = JSON.stringify(lines);
    if (json === shown) return;
    shown = json;
    rows = lines.map(panelRow);
  });

  const checked = $derived(rowLines(rows));

  function save() {
    const next = checked.lines;
    const json = JSON.stringify(next);
    if (json === shown) return;
    shown = json;
    rows.forEach((row, i) => (row.saved = checked.saved[i]));
    onChange(next);
  }

  function remove(i) {
    rows.splice(i, 1);
    save();
  }
</script>

<div class="panels">
  {#each rows as row, i}
    <div class="panel">
      <input class="name" bind:value={row.name} onchange={save} spellcheck="false" maxlength="60" placeholder={t("Nombre")} aria-label={t("Nombre")} class:invalid={checked.errors[i] === "name"} />
      <input class="url" bind:value={row.url} onchange={save} spellcheck="false" placeholder={t("https://… o localhost:3000")} aria-label={t("Dirección")} class:invalid={checked.errors[i] === "url"} />
      <div class="where"><Combo id="web-panel-where-{i}" wide value={row.window ? "window" : ""} options={[{ value: "", label: t("Panel") }, ...(row.window || hasFeature("desktopApps") ? [{ value: "window", label: t("Ventana") }] : [])]} onChange={(v) => { Object.assign(row, { window: v === "window", browser: null, profile: null }); save(); }} /></div>
      <div class="where"><Combo id="web-panel-profile-{i}" wide allowCustom={!row.window} customHint={t("perfil nuevo")} searchPlaceholder={row.window ? t("Buscar…") : t("Elige o escribe uno nuevo…")} value={profileKey(row.browser, row.profile)} options={profileOptions(row, own, user, t)} onChange={(v) => { Object.assign(row, profileFrom(v, row.browser)); save(); }} /></div>
      <button class="remove" title={t("Borrar")} aria-label={t("Borrar")} onclick={() => remove(i)}><Icon name="trash" size={14} /></button>
      {#if checked.errors[i] && (row.name || row.url)}
        <p>{checked.errors[i] === "name" ? t("Falta el nombre o ya está en uso: no se guarda.") : checked.errors[i] === "url" ? t("Un panel solo abre direcciones https o http locales.") : t("Nombre de perfil inválido: usa letras, números, - y _")}</p>
      {/if}
    </div>
  {/each}
  <button class="add" onclick={() => rows.push(panelRow(""))}><Icon name="plus" size={13} /> {t("Agregar panel web")}</button>
</div>

<style>
  .panels { flex: 1; min-width: 0; container-type: inline-size; display: flex; flex-direction: column; gap: 6px; }
  .panel { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.6fr) 100px minmax(0, 1.2fr) 28px; align-items: center; gap: 6px; }
  input { height: 28px; min-width: 0; padding: 0 8px; border: 1px solid var(--border); border-radius: var(--radius-ctl); background: var(--bg-input, var(--bg-panel)); color: var(--fg); font: inherit; outline: none; }
  input:focus { border-color: var(--accent); }
  input::placeholder { color: var(--fg-faint); }
  .invalid { border-color: var(--danger); }
  .url { font-family: var(--font-mono); font-size: 12px; }
  .where { min-width: 0; }
  p { grid-column: 1 / -1; margin: 0; font-size: 12px; color: var(--danger); }
  button { display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 10px; border: 1px solid var(--border); border-radius: var(--radius-ctl); background: none; color: var(--fg-muted); font: inherit; cursor: pointer; transition: background var(--ease), color var(--ease); }
  button:hover { background: var(--bg-selected); color: var(--fg); }
  .remove { padding: 0 6px; border-color: transparent; }
  .add { align-self: flex-start; }
  @container (max-width: 520px) {
    .panel { grid-template-columns: 1fr 1fr 28px; padding-bottom: 6px; border-bottom: 1px solid var(--line); }
    .url { grid-column: 1 / -1; grid-row: 2; }
    .name { grid-column: 1 / 3; }
    .remove { grid-column: 3; grid-row: 1; }
  }
</style>
