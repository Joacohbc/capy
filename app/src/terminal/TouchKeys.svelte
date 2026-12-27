<script>
  // Keys a phone keyboard lacks, in a bar under the terminal. Pressing one never moves the focus,
  // so the keyboard stays as it was: open while typing, closed while answering an agent's menu.
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { TOUCH_KEYS } from "@/terminal/touch.js";

  let { armed, onKey, onArm, onPaste } = $props();

  const names = { up: t("Flecha arriba"), down: t("Flecha abajo"), left: t("Flecha izquierda"), right: t("Flecha derecha"), enter: "Enter", interrupt: "Ctrl+C", backtab: "Shift+Tab" };
</script>

<div class="keys" role="toolbar" tabindex="-1" aria-label={t("Teclas de la terminal")} onmousedown={(e) => e.preventDefault()}>
  {#each TOUCH_KEYS as k (k.id)}
    <button
      type="button"
      class:on={k.modifier && armed[k.modifier]}
      aria-label={names[k.id] ?? k.label}
      aria-pressed={k.modifier ? armed[k.modifier] : undefined}
      onclick={() => (k.modifier ? onArm(k.modifier) : onKey(k))}
    >{#if k.icon}<Icon name={k.icon} size={16} />{:else}{k.label}{/if}</button>
  {/each}
  <button type="button" onclick={onPaste}>{t("Pegar")}</button>
</div>

<style>
  .keys { display: flex; flex-shrink: 0; gap: 3px; padding: 4px 16px 4px 3px; overflow-x: auto; mask-image: linear-gradient(to right, #000 calc(100% - 16px), transparent); background: var(--bg-app); border-top: 1px solid var(--line); scrollbar-width: none; }
  .keys::-webkit-scrollbar { display: none; }
  button { display: grid; place-items: center; flex: 1 0 auto; min-width: 38px; height: 40px; padding: 0 6px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); color: var(--fg); font: inherit; font-size: 13px; cursor: pointer; touch-action: manipulation; }
  button:active { background: var(--bg-selected); }
  button.on { background: var(--accent); border-color: var(--accent); color: var(--accent-fg); }
</style>
