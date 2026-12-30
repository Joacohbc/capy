<script>
  import { untrack } from "svelte";
  let { draft = "", onDraft = () => {} } = $props();
  // Like the real one, it reads both once.
  const [opened, give] = untrack(() => [draft, onDraft]);
  let text = opened;
  export const flush = async () => give(text);
</script>

<div data-draft={opened} ondraft={(e) => give((text = e.detail))}></div>
