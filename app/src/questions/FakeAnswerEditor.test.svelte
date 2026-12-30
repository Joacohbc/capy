<script>
  let { draft = "", onDraft = () => {} } = $props();
  export const flush = async () => {};
</script>

<div data-draft={draft} ondraft={(e) => onDraft(e.detail)}></div>
