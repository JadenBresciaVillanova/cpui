<script>
  // One gallery example in a Svelte component: the instance it creates, sized like the bench's.
  import { onMount } from 'svelte';
  import * as echarts from 'echarts';

  let { width, height, run } = $props();
  let el;

  onMount(() => {
    const chart = echarts.init(el, null, { renderer: 'canvas', width, height });
    run(chart);
    return () => chart.dispose();
  });
</script>

<div class="frame" bind:this={el} style:width="{width}px" style:height="{height}px"></div>
