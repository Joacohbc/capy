<script>
  import Icon from "@/lib/Icon.svelte";
  import { t, tn } from "@/lib/i18n.js";

  const pretty = (chord) => chord.split("+").map((k) => (k.length === 1 ? k.toUpperCase() : k[0].toUpperCase() + k.slice(1))).join("+");

  let { spaceName = "", spacePath = "", branch = null, agents = 0, waiting = 0, paletteChord = "", onToggleGit = () => {}, onPalette = () => {}, update = null, onUpdate = () => {} } = $props();
</script>

<footer class="status" data-tauri-drag-region data-pet-ground>
  <span class="item" title={spacePath}><Icon name="monitor" size={12} />{spaceName}</span>
  {#if branch}<button class="item" title={t("Cambios de git (Ctrl+Shift+G)")} onclick={onToggleGit}><Icon name="branch" size={12} />{branch}</button>{/if}
  <span class="item"><span class="dot" class:waiting={waiting > 0} class:off={!agents}></span>{tn(agents, "{n} agente", "{n} agentes")}{#if waiting} · {t("{n} esperando", { n: waiting })}{/if}</span>
  <span class="fill" data-tauri-drag-region></span>
  {#if update}
    <button class="item update" class:ready={update.state === "ready"} disabled={update.state === "installing"} onclick={onUpdate}
      title={update.state === "ready" ? t("Reinicia capy en la nueva versión; las terminales siguen abiertas") : t("Descarga e instala la nueva versión")}>
      <Icon name="up" size={12} />
      {#if update.state === "ready"}{t("Reiniciar para v{version}", { version: update.version })}{:else if update.state === "installing"}{t("Instalando v{version}…", { version: update.version })}{:else}{t("Actualizar a v{version}", { version: update.version })}{/if}
    </button>
  {/if}
  <button class="item" title={t("Paleta de comandos")} onclick={onPalette}>{#if paletteChord}<kbd>{pretty(paletteChord)}</kbd>{/if}{t("comandos")}</button>
</footer>

<style>
  .status { display: flex; align-items: center; gap: 4px; height: 24px; padding: 0 var(--gap); flex-shrink: 0; background: var(--bg-app); font-size: 11px; color: var(--fg-faint); white-space: nowrap; overflow: hidden; }
  .item { display: inline-flex; align-items: center; gap: 5px; height: 20px; padding: 0 6px; border: 0; border-radius: var(--radius-chip); background: none; color: inherit; font: inherit; }
  button.item { cursor: pointer; transition: background var(--ease), color var(--ease); }
  button.item:hover { background: var(--bg-hover); color: var(--fg); }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--accent); }
  .dot.waiting { background: var(--warning); }
  .dot.off { background: var(--fg-faint); }
  .update { color: var(--accent); }
  .update.ready { background: color-mix(in srgb, var(--accent) 15%, transparent); color: var(--fg); }
  .update:disabled { cursor: default; opacity: 0.7; }
  .fill { flex: 1; align-self: stretch; }
  kbd { font-family: var(--font-mono); font-size: 10px; margin-right: 2px; padding: 0 4px; border: 1px solid var(--line); border-radius: var(--radius-chip); }
</style>
