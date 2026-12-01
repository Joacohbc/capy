<script>
  import Icon from "../lib/Icon.svelte";
  import { t, tn } from "../lib/i18n.js";

  const pretty = (chord) => chord.split("+").map((k) => (k.length === 1 ? k.toUpperCase() : k[0].toUpperCase() + k.slice(1))).join("+");

  let { spaceName = "", spacePath = "", branch = null, agents = 0, waiting = 0, paletteChord = "", onToggleGit = () => {}, onPalette = () => {} } = $props();
</script>

<footer class="status" data-tauri-drag-region>
  <span class="item" title={spacePath}><Icon name="monitor" size={12} />{spaceName}</span>
  {#if branch}<button class="item" title={t("Cambios de git (Ctrl+Shift+G)")} onclick={onToggleGit}><Icon name="branch" size={12} />{branch}</button>{/if}
  <span class="item"><span class="dot" class:waiting={waiting > 0} class:off={!agents}></span>{tn(agents, "{n} agente", "{n} agentes")}{#if waiting} · {t("{n} esperando", { n: waiting })}{/if}</span>
  <span class="fill" data-tauri-drag-region></span>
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
  .fill { flex: 1; align-self: stretch; }
  kbd { font-family: var(--font-mono); font-size: 10px; margin-right: 2px; padding: 0 4px; border: 1px solid var(--line); border-radius: var(--radius-chip); }
</style>
