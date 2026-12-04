<script>
  import { onDestroy, onMount, untrack } from "svelte";
  import { EditorState } from "@codemirror/state";
  import { EditorView } from "@codemirror/view";
  import { basicSetup } from "codemirror";
  import { cmTheme, languageFor } from "@/editor/cm.js";
  import { t } from "@/lib/i18n.js";

  let {
    path,
    diff,
    inline = false,
    themeTick = 0,
    tokenColors = [],
    onFocusRequest = () => {},
  } = $props();

  let host;
  let merge = null;
  let single = null;
  let language = null;
  let mounted = false;
  let buildGen = 0;

  const themeRequest = $derived(themeTick);
  const inlineMode = $derived(inline);

  function sideExtensions() {
    return [
      basicSetup,
      EditorState.readOnly.of(true),
      EditorView.editable.of(false),
      cmTheme(true, tokenColors),
      language ?? [],
      EditorView.domEventHandlers({ mousedown: () => onFocusRequest() }),
    ];
  }

  function destroyView() {
    merge?.destroy();
    single?.destroy();
    merge = single = null;
  }

  async function build() {
    const gen = ++buildGen;
    if (!mounted || !host || !diff || diff.missing || diff.binary || diff.original === diff.modified) {
      destroyView();
      return;
    }
    const { MergeView, unifiedMergeView } = await import("@codemirror/merge");
    if (gen !== buildGen || !mounted || !host) return;
    destroyView();
    const collapse = { margin: 3, minSize: 6 };
    if (inline) {
      single = new EditorView({
        parent: host,
        state: EditorState.create({
          doc: diff.modified,
          extensions: [sideExtensions(), unifiedMergeView({ original: diff.original, mergeControls: false, collapseUnchanged: collapse, gutter: true })],
        }),
      });
    } else {
      merge = new MergeView({
        parent: host,
        a: { doc: diff.original, extensions: sideExtensions() },
        b: { doc: diff.modified, extensions: sideExtensions() },
        collapseUnchanged: collapse,
        gutter: true,
      });
    }
  }

  $effect(() => {
    void themeRequest;
    void inlineMode;
    void diff;
    untrack(() => { if (mounted) build(); });
  });

  onMount(async () => {
    mounted = true;
    const lang = (await languageFor(path).catch(() => null))?.support ?? null;
    if (!mounted) return;
    language = lang;
    await build();
  });

  onDestroy(() => {
    mounted = false;
    buildGen++;
    destroyView();
  });
</script>

{#if diff?.missing}
  <p class="msg">{t("El archivo no está en el diff del PR.")}</p>
{:else if diff?.binary}
  <p class="msg">{t("Archivo binario: no se puede mostrar el diff.")}</p>
{:else if diff && diff.original === diff.modified}
  <p class="msg">{t("Sin cambios en este archivo.")}</p>
{:else}
  <div class="block-host" bind:this={host}></div>
{/if}

<style>
  .msg { margin: 0; padding: 8px 12px; color: var(--fg-muted); font-size: 12px; }
  .block-host { width: 100%; overflow-x: auto; }
  .block-host :global(.cm-editor) { font-size: 12px; }
</style>
