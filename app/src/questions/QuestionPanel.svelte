<script>
  // What an agent asks with `ask`: its context, the options and an editor for the answer, which
  // goes to the terminal of that agent and nowhere else.
  import { onMount } from "svelte";
  import MarkdownViewer from "@/viewers/MarkdownViewer.svelte";
  import { invoke } from "@/lib/ipc.js";
  import { hasFeature } from "@/lib/platform.js";
  import { t } from "@/lib/i18n.js";
  import { answerText, whyNotSend } from "@/questions/questions.js";

  let {
    state: asked,
    /** What the daemon sees in the terminal that asked: `{ agent, state }` or null. */
    agent = null,
    /** This window has seen that agent since it asked, so Enter is safe. */
    isKnown = false,
    focused = false,
    themeTick = 0,
    tokenColors = null,
    zoom = 1,
    onState = () => {},
    onNotice = () => {},
    onFocusRequest = () => {},
    onOpenPath = () => {},
  } = $props();

  const isHere = hasFeature("agentPanels");
  let editor = $state.raw(null);
  let isContextGone = $state(false);
  let isSending = $state(false);
  let wasTaken = $state(false);
  let error = $state("");
  const refusal = $derived(whyNotSend(asked, agent));

  onMount(() => {
    if (!isHere || !asked.context) return;
    invoke("file_read", { path: asked.context, host: null }).catch(() => (isContextGone = true));
  });

  // A click on the chosen option takes it back.
  const choose = (index) => onState({ option: asked.option === index ? null : index });

  async function send({ again = false } = {}) {
    if (isSending) return;
    isSending = true;
    error = "";
    try {
      await editor?.flush();
      // The editor may just have given its last edits.
      const reason = whyNotSend(asked, agent);
      if (reason) throw reason;
      const { id, terminal, started, agent: name } = asked;
      const sent = await invoke("question_answer", { asker: { id, terminal, started, agent: name }, text: answerText(asked), enter: isKnown, again });
      if (sent) onState({ answered: isKnown ? "sent" : "typed" });
      else wasTaken = true;
    } catch (e) {
      error = String(e?.message ?? e);
    }
    isSending = false;
  }
</script>

{#if !isHere}
  <p class="elsewhere">{t("Ábrelo en capy de escritorio")}</p>
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="question" onmousedown={onFocusRequest}>
    {#if asked.context && !isContextGone}
      <div class="context">
        <MarkdownViewer isBare path={asked.context} relativePath="" {focused} {themeTick} {tokenColors} {zoom} {onOpenPath} {onNotice} />
      </div>
    {/if}
    <div class="ask" style="font-size:{13 * zoom}px">
      {#if isContextGone}<p class="note">{t("El contexto de esta pregunta ya no está")}</p>{/if}
      <h2>{asked.question}</h2>
      {#if asked.answered}
        <p class="note" role="status">{asked.answered === "sent" ? t("Respuesta enviada a {agent}", { agent: asked.agent }) : t("La respuesta quedó escrita en la terminal de {agent}: pulsa Enter allí para enviarla", { agent: asked.agent })}</p>
        <pre>{answerText(asked)}</pre>
      {:else}
        <div class="form">
          {#if asked.options?.length}
            <div class="options" role="radiogroup" aria-label={asked.question}>
              {#each asked.options as option, index (index)}
                <label class:on={asked.option === index}>
                  <input type="radio" name="option-{asked.id}" checked={asked.option === index} onclick={() => choose(index)} />
                  <span>{option}</span>
                </label>
              {/each}
            </div>
          {/if}
          <div class="write" role="group" aria-label={t("Tu respuesta")}>
            {#await import("@/questions/AnswerEditor.svelte") then { default: AnswerEditor }}
              <AnswerEditor bind:this={editor} draft={asked.draft ?? ""} onDraft={(draft) => onState({ draft })} {onNotice} {zoom} />
            {/await}
          </div>
          <footer>
            <span class="status" class:failed={Boolean(error)} role="status">
              {#if error}{error}{:else if wasTaken}{t("Ya se respondió")}{:else if refusal}{refusal}{:else if !isKnown}{t("Se escribirá en su terminal sin pulsar Enter")}{/if}
            </span>
            <button class:primary={!wasTaken} onclick={() => send({ again: wasTaken })} disabled={isSending || Boolean(refusal)}>{wasTaken ? t("Volver a enviar") : t("Enviar respuesta")}</button>
          </footer>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .elsewhere { display: grid; place-items: center; height: 100%; margin: 0; padding: 16px; text-align: center; font-size: 12px; color: var(--fg-muted); }
  .question { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg-card); }
  .context { position: relative; flex: 1 1 50%; min-height: 0; border-bottom: 1px solid var(--line); }
  .ask { flex: 1 1 50%; min-height: 0; display: flex; flex-direction: column; gap: 10px; padding: 12px; overflow: auto; color: var(--fg); }
  h2 { margin: 0; font-size: 1.1em; font-weight: 600; overflow-wrap: anywhere; }
  .note { margin: 0; font-size: 12px; color: var(--fg-muted); }
  pre { margin: 0; padding: 10px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: var(--bg-app); font: inherit; white-space: pre-wrap; overflow-wrap: anywhere; }
  .form { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: 10px; }
  .options { display: flex; flex-direction: column; gap: 4px; }
  .options label { display: flex; align-items: baseline; gap: 8px; padding: 6px 10px; border: 1px solid var(--line); border-radius: var(--radius-ctl); cursor: pointer; transition: background var(--ease), border-color var(--ease); }
  .options label:hover { background: var(--bg-hover); }
  .options label.on { background: var(--bg-selected); border-color: var(--accent); }
  .options input { appearance: none; align-self: center; flex-shrink: 0; width: 14px; height: 14px; margin: 0; border: 1px solid var(--fg-muted); border-radius: 50%; }
  .options input:checked { border: 4px solid var(--accent); }
  .options input:focus-visible { outline: 1px solid var(--accent); outline-offset: 2px; }
  .options span { min-width: 0; overflow-wrap: anywhere; }
  .write { flex: 1; min-height: 150px; display: flex; border: 1px solid var(--line); border-radius: var(--radius-ctl); overflow: hidden; }
  .write:focus-within { border-color: var(--accent); }
  footer { display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 8px; }
  .status { flex: 1 1 140px; min-width: 0; font-size: 12px; color: var(--fg-muted); overflow-wrap: anywhere; }
  .status.failed { color: var(--danger); }
  footer button { height: 28px; padding: 0 12px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: var(--bg-selected); color: var(--fg); font: inherit; font-size: 12px; cursor: pointer; }
  footer button:hover:not(:disabled) { background: var(--bg-hover); }
  footer button:disabled { opacity: 0.4; cursor: default; }
  footer .primary { background: var(--accent); border-color: transparent; color: var(--accent-fg); font-weight: 600; }
  footer .primary:hover:not(:disabled) { background: var(--accent); filter: brightness(1.1); }
</style>
