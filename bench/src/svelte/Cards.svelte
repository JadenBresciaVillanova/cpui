<!-- A dashboard of project cards, three to a row, not virtualized (as in the CPUI scene). A filter
     input filters them; `update:on` changes every card's progress on every frame. -->
<script>
  import { onMount } from 'svelte';
  import { Input } from '$lib/components/ui/input/index.js';
  import Shell from './Shell.svelte';
  import Project from './Project.svelte';

  let { data } = $props();
  let filter = $state('');
  let tick = $state(0);

  const shown = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return data;
    return data.filter((r) => `project ${r.id}`.includes(q) || r.name.toLowerCase().includes(q));
  });
  const lines = $derived.by(() => {
    const out = [];
    for (let i = 0; i < shown.length; i += 3) out.push(shown.slice(i, i + 3));
    return out;
  });

  // `update:on`: a new tick each frame, once the previous one has reached the DOM.
  let updating = false;
  let pending = false;
  onMount(() => {
    const loop = () => {
      if (!updating) return;
      if (!pending) {
        pending = true;
        tick++;
      }
      requestAnimationFrame(loop);
    };
    __bench.onAction = (name) => {
      if (name === 'update:on' && !updating) {
        updating = true;
        requestAnimationFrame(loop);
      } else if (name === 'update:off') {
        updating = false;
      }
    };
    __bench.ready();
  });
  $effect(() => {
    tick;
    if (pending) {
      pending = false;
      __bench.appFrame();
    }
  });
</script>

<Shell title="Projects" detail="{data.length} cards">
  <div class="flex items-center gap-3 px-4 py-2">
    <!-- svelte-ignore a11y_autofocus -->
    <Input autofocus class="w-80" placeholder="Filter projects…" bind:value={filter} />
    <span class="text-muted-foreground text-sm">{shown.length} shown</span>
  </div>
  <div class="min-h-0 flex-1 overflow-auto p-4">
    <div class="flex flex-col gap-4">
      {#each lines as line, i (i)}
        <div class="flex gap-4">
          {#each line as row (row.id)}
            <Project {row} {tick} />
          {/each}
          {#each { length: 3 - line.length } as _, k (k)}
            <div class="flex-1"></div>
          {/each}
        </div>
      {/each}
    </div>
  </div>
</Shell>
