<script>
  import { untrack } from "svelte";
  import QuestionPanel from "@/questions/QuestionPanel.svelte";
  let { question } = $props();
  let focused = $state(true);
  let shown = $state.raw(untrack(() => question));
  export const patch = (change) => (shown = { ...shown, ...change });
  export const setFocus = (value) => (focused = value);
</script>

<QuestionPanel state={shown} isKnown onState={patch} agent={{ agent: "claude", state: "done" }} {focused} />
