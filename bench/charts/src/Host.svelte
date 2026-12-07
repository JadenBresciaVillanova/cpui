<script>
  // One example in the docs' preview frame: 16 px of padding on the surface color.
  let { component: Example, width, onready, onerror } = $props();
  let ref = $state();
  $effect(() => {
    if (ref !== undefined) onready(ref);
  });
</script>

<div class="frame relative p-4 bg-surface-100" style:width="{width}px">
  <svelte:boundary onerror={(e) => onerror(e)}>
    <Example bind:this={ref} />
    {#snippet pending()}{/snippet}
  </svelte:boundary>
</div>
