<script>
  import { onMount } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import Icon from "@/lib/Icon.svelte";
  import WebPanelsSetting from "@/browser/WebPanelsSetting.svelte";
  import LinkedDevices from "@/settings/LinkedDevices.svelte";
  import Combo from "@/lib/Combo.svelte";
  import { DEFAULT_SETTINGS, matchesQuery, settingsSchema, withBundledFonts } from "@/lib/settings.js";
  import { t } from "@/lib/i18n.js";

  const OTHER_FILES = [
    { name: "keys", label: t("Atajos de teclado"), description: t("Reasigna o desactiva atajos (keys.json).") },
    { name: "agents", label: t("Agentes"), description: t("Agrega o desactiva agentes detectados (agents.json).") },
    { name: "aliases", label: t("Alias de comandos"), description: t("Comandos de la paleta «>» (aliases.json).") },
  ];

  let { settings, onSet, onOpenJson, onConfirm, onFocusRequest = () => {} } = $props();

  const SCHEMA = settingsSchema();
  let query = $state("");
  let themes = $state([]);
  let monoFonts = $state([]);
  let allFonts = $state([]);

  const visible = $derived(SCHEMA.filter((item) => matchesQuery(item, query)));
  const hasDevices = $derived(matchesQuery({ key: "web.devices", label: t("Dispositivos vinculados"), description: t("Navegadores y teléfonos"), section: "capy-web" }, query));
  const sections = $derived([...new Set(visible.map((i) => i.section))]);
  const isDefault = (key) => JSON.stringify(settings[key]) === JSON.stringify(DEFAULT_SETTINGS[key]);

  function setNumber(item, raw) {
    const value = Number(raw);
    if (!Number.isFinite(value)) return;
    onSet(item.key, Math.min(item.max, Math.max(item.min, value)));
  }

  let invalid = $state({});

  /** Saves a text setting only if it passes the item's check; otherwise marks the field. */
  function setText(item, raw) {
    const value = raw.trim() || null;
    const ok = value === null || !item.validate || item.validate(value);
    invalid = { ...invalid, [item.key]: !ok };
    if (ok) onSet(item.key, value);
  }

  function setList(item, text) {
    const list = text.split("\n").map((l) => l.trim()).filter(Boolean);
    if (JSON.stringify(list) !== JSON.stringify(settings[item.key])) onSet(item.key, list);
  }

  function jump(section) {
    document.getElementById(`settings-${section}`)?.scrollIntoView({ block: "start", behavior: "smooth" });
  }

  onMount(async () => {
    const [t, mono, all] = await Promise.all([
      invoke("theme_list").catch(() => []),
      invoke("font_list", { monospace: true }).catch(() => []),
      invoke("font_list", { monospace: false }).catch(() => []),
    ]);
    themes = t;
    monoFonts = withBundledFonts(mono);
    allFonts = withBundledFonts(all);
  });
</script>


<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="settings" onmousedown={onFocusRequest}>
  <header>
    <span class="title">{t("Ajustes")}</span>
    <input class="search" bind:value={query} placeholder={t("Buscar ajustes")} spellcheck="false" />
    <div class="switch" role="tablist">
      <button class="on" role="tab" aria-selected="true">Visual</button>
      <button role="tab" aria-selected="false" onclick={() => onOpenJson("settings")}>JSON</button>
    </div>
  </header>
  <div class="body">
    <nav>
      {#each sections as section}<button onclick={() => jump(section)}>{section}</button>{/each}
      {#if hasDevices}<button onclick={() => jump("Dispositivos")}>{t("Dispositivos vinculados")}</button>{/if}
      {#if !query}<button onclick={() => jump("Archivos")}>{t("Otros archivos")}</button>{/if}
    </nav>
    <div class="content">
      {#each sections as section}
        <section id="settings-{section}">
          <h2>{section}</h2>
          {#each visible.filter((i) => i.section === section) as item (item.key)}
            <div class="row" class:modified={!isDefault(item.key)}>
              <div class="text">
                <label for="set-{item.key}">{item.label}</label>
                <code>{item.key}</code>
                {#if item.description}<p>{item.description}</p>{/if}
              </div>
              <div class="control" class:full={item.type === "webPanels"}>
                {#if item.type === "webPanels"}
                  <WebPanelsSetting lines={settings[item.key]} onChange={(list) => onSet(item.key, list)} />
                {:else if item.type === "boolean"}
                  <button id="set-{item.key}" class="toggle" class:on={settings[item.key]} role="switch" aria-checked={settings[item.key]} aria-label={item.label} onclick={() => onSet(item.key, !settings[item.key])}><span></span></button>
                {:else if item.type === "number"}
                  <input id="set-{item.key}" type="range" min={item.min} max={item.max} step={item.step} value={settings[item.key]} onchange={(e) => setNumber(item, e.currentTarget.value)} />
                  <input class="num" type="number" min={item.min} max={item.max} step={item.step} value={settings[item.key]} onchange={(e) => setNumber(item, e.currentTarget.value)} />
                  {#if item.unit}<span class="unit">{item.unit}</span>{/if}
                {:else if item.type === "font"}
                  {@const fonts = item.mono ? monoFonts : allFonts}
                  {@const own = settings[item.key]}
                  <div class="wide"><Combo
                    id="set-{item.key}"
                    wide
                    value={own ?? ""}
                    options={[{ value: "", label: t("Por defecto") }, ...(own && !fonts.includes(own) ? [own] : []), ...fonts]}
                    searchPlaceholder={t("Buscar fuente…")}
                    onChange={(v) => onSet(item.key, v || null)}
                  /></div>
                {:else if item.type === "theme"}
                  <div class="wide"><Combo
                    id="set-{item.key}"
                    wide
                    value={settings.theme ?? ""}
                    options={[{ value: "", label: t("Dark (por defecto)") }, ...(settings.theme && !themes.includes(settings.theme) ? [settings.theme] : []), ...themes]}
                    searchPlaceholder={t("Buscar tema…")}
                    onChange={(v) => onSet("theme", v || null)}
                  /></div>
                {:else if item.type === "choice"}
                  <div class="wide"><Combo id="set-{item.key}" wide value={settings[item.key] ?? ""} options={item.options} onChange={(v) => onSet(item.key, v || null)} /></div>
                {:else if item.type === "text"}
                  <input id="set-{item.key}" class="wide" class:invalid={invalid[item.key]} type="text" spellcheck="false" placeholder={item.placeholder ?? ""} value={settings[item.key] ?? ""} title={invalid[item.key] ? t("Valor no válido: no se guardó") : ""} onchange={(e) => setText(item, e.currentTarget.value)} />
                {:else if item.type === "list"}
                  <textarea id="set-{item.key}" class="wide" rows="3" spellcheck="false" placeholder={item.placeholder ?? t("Un patrón por línea")} value={settings[item.key].join("\n")} onblur={(e) => setList(item, e.currentTarget.value)}></textarea>
                {/if}
                <button class="reset" title={t("Restablecer valor por defecto")} disabled={isDefault(item.key)} onclick={() => onSet(item.key, null)}><Icon name="reset" size={14} /></button>
              </div>
            </div>
          {/each}
        </section>
      {:else}
        {#if !hasDevices}<p class="empty">{t("Ningún ajuste coincide con «{query}».", { query })}</p>{/if}
      {/each}
      {#if hasDevices}
        <section id="settings-Dispositivos">
          <h2>{t("Dispositivos vinculados")}</h2>
          <LinkedDevices {onConfirm} />
        </section>
      {/if}
      {#if !query}
        <section id="settings-Archivos">
          <h2>{t("Otros archivos")}</h2>
          {#each OTHER_FILES as file}
            <div class="row">
              <div class="text"><span class="label">{file.label}</span><p>{file.description}</p></div>
              <div class="control"><button class="open" onclick={() => onOpenJson(file.name)}>{t("Editar JSON")}</button></div>
            </div>
          {/each}
        </section>
      {/if}
    </div>
  </div>
</div>

<style>
  .settings { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg); color: var(--fg); user-select: none; }
  header { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; padding: 10px 16px; border-bottom: 1px solid var(--border); flex-shrink: 0; }
  .title { font-weight: 600; font-size: 14px; }
  .search { flex: 1 1 160px; max-width: 420px; min-width: 0; }
  input, select, textarea { background: var(--bg-input, var(--bg-panel)); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius-ctl); padding: 4px 8px; font: inherit; outline: none; }
  input:focus, select:focus, textarea:focus { border-color: var(--accent); }
  input.invalid { border-color: var(--danger); }
  input::placeholder { color: var(--fg-faint); }
  .switch { display: flex; margin-left: auto; border: 1px solid var(--border); border-radius: var(--radius-ctl); overflow: hidden; }
  .switch button { background: none; border: 0; color: var(--fg-muted); padding: 4px 12px; font: inherit; cursor: pointer; }
  .switch button.on { background: var(--bg-selected); color: var(--fg); }
  .body { flex: 1; min-height: 0; display: flex; container-type: inline-size; }
  nav { width: 170px; flex-shrink: 0; padding: 12px 8px; display: flex; flex-direction: column; gap: 2px; border-right: 1px solid var(--border); }
  nav button { background: none; border: 0; color: var(--fg-muted); text-align: left; padding: 5px 10px; border-radius: var(--radius-ctl); font: inherit; cursor: pointer; }
  nav button:hover { background: var(--bg-hover); color: var(--fg); }
  .content { flex: 1; min-width: 0; overflow-y: auto; padding: 8px 24px 40px; user-select: text; }
  /* After the rules it overrides: a container query adds no specificity. */
  @container (max-width: 640px) { nav { display: none; } .content { padding: 8px 12px 40px; } }
  h2 { font-size: 13px; font-weight: 600; margin: 18px 0 6px; color: var(--fg); }
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 24px; padding: 10px 12px; border-radius: var(--radius-card); border-left: 2px solid transparent; }
  .row:hover { background: var(--bg-hover); }
  .row.modified { border-left-color: var(--accent); }
  .text { flex: 1 1 220px; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .text label, .text .label { font-weight: 500; }
  code { font-family: var(--font-mono); font-size: 11px; color: var(--fg-muted); }
  p { margin: 2px 0 0; font-size: 12px; color: var(--fg-muted); }
  .control.full { flex-basis: 100%; align-items: flex-start; }
  .control { display: flex; align-items: center; gap: 8px; flex: 0 1 auto; min-width: 0; margin-left: auto; }
  .wide { width: 260px; max-width: 100%; min-width: 0; }
  select { appearance: none; padding-right: 26px; background-image: linear-gradient(45deg, transparent 50%, var(--fg-muted) 50%), linear-gradient(135deg, var(--fg-muted) 50%, transparent 50%); background-position: right 13px center, right 8px center; background-size: 5px 5px; background-repeat: no-repeat; }
  select option { background: var(--bg-raised); color: var(--fg); }
  input[type="number"] { appearance: textfield; }
  input[type="number"]::-webkit-inner-spin-button { display: none; }
  textarea { resize: vertical; font-family: var(--font-mono); font-size: 12px; }
  input[type="range"] { width: 140px; accent-color: var(--accent); padding: 0; border: 0; background: none; }
  .num { width: 64px; }
  .unit { color: var(--fg-muted); font-size: 12px; width: 16px; }
  .toggle { width: 34px; height: 18px; border-radius: 9px; border: 0; background: var(--bg-selected); position: relative; cursor: pointer; padding: 0; }
  .toggle span { position: absolute; top: 2px; left: 2px; width: 14px; height: 14px; border-radius: 50%; background: var(--fg-muted); transition: left 100ms; }
  .toggle.on { background: var(--accent); }
  .toggle.on span { left: 18px; background: var(--accent-fg); }
  .reset { display: grid; place-items: center; width: 24px; height: 24px; background: none; border: 0; border-radius: var(--radius-ctl); color: var(--fg-muted); cursor: pointer; }
  .reset:hover:not(:disabled) { background: var(--bg-selected); color: var(--fg); }
  .reset:disabled { visibility: hidden; }
  .open { background: var(--bg-selected); border: 1px solid var(--border); color: var(--fg); padding: 4px 12px; border-radius: var(--radius-ctl); font: inherit; cursor: pointer; }
  .open:hover { border-color: var(--accent); }
  .empty { padding: 16px 0; }
</style>
