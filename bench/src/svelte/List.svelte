<!-- A virtual list, as shadcn-svelte users build one: TanStack Virtual with shadcn styling. -->
<script>
  import { createVirtualizer } from '@tanstack/svelte-virtual';
  import { money } from '../data.js';
  import Shell from './Shell.svelte';
  import StatusBadge from './StatusBadge.svelte';
  import { overscan } from './common.js';

  let { data } = $props();
  let parent = $state(null);
  const virtualizer = createVirtualizer({
    count: data.length,
    getScrollElement: () => parent,
    estimateSize: () => 32,
    overscan: overscan(),
  });
  const items = $derived($virtualizer.getVirtualItems());
  $effect(() => {
    if (items.length) __bench.ready();
  });
</script>

<Shell title="Virtual list" detail="{data.length} rows">
  <div bind:this={parent} class="min-h-0 flex-1 overflow-auto">
    <div style="height: {$virtualizer.getTotalSize()}px; position: relative">
      {#each items as item (item.key)}
        {@const r = data[item.index]}
        <div class="absolute inset-x-0 top-0 flex h-8 items-center gap-4 px-4 text-sm" style="transform: translateY({item.start}px)">
          <span class="text-muted-foreground w-16 shrink-0">{r.id}</span>
          <span class="w-40 shrink-0 truncate">{r.name}</span>
          <span class="min-w-0 flex-1 truncate">{r.email}</span>
          <StatusBadge row={r} />
          <span class="w-24 shrink-0 text-right">{money(r.amount)}</span>
        </div>
      {/each}
    </div>
  </div>
</Shell>
