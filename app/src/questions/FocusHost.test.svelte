<script>
  import QuestionPanel from "@/questions/QuestionPanel.svelte";
  let { question } = $props();
  let focused = $state(true);
  export const setFocus = (value) => (focused = value);
</script>

<QuestionPanel state={question} agent={{ agent: "claude", state: "done" }} {focused} />
