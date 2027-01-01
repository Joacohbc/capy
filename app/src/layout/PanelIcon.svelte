<script>
  import Icon from "@/lib/Icon.svelte";

  let { icon = null, size = 14 } = $props();
</script>

{#if icon?.url}
  <img class="panel-icon" src={icon.url} alt="" width={size} height={size} draggable="false" />
{:else if icon?.name}
  <span class="panel-icon" style={icon.tone ? `color: var(${icon.tone})` : null}>
    <Icon name={icon.name} size={size} />
  </span>
{/if}

<style>
  .panel-icon { display: block; flex-shrink: 0; }
  span.panel-icon { display: inline-flex; }
</style>
