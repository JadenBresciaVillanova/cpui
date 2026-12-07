<!-- shadcn-svelte's chart: Chart.Container around a LayerChart LineChart (SVG), without points,
     tooltip or highlight, as in the CPUI and ECharts scenes. -->
<script>
  import { onMount } from 'svelte';
  import { LineChart } from 'layerchart';
  import * as Chart from '$lib/components/ui/chart/index.js';
  import Shell from './Shell.svelte';

  let { data: series } = $props();
  const config = { y: { label: 'Value', color: 'var(--chart-1)' } };
  const build = () => {
    const n = series.ys.length;
    const points = new Array(n);
    for (let i = 0; i < n; i++) points[i] = { x: series.first + i, y: series.ys[i] };
    return points;
  };
  // Raw state: a new array each update, not a deep proxy over every point.
  let points = $state.raw(build());

  // `stream:on`: advance and redraw each frame, once the previous update reached the DOM.
  let streaming = false;
  let pending = false;
  onMount(() => {
    const loop = () => {
      if (!streaming) return;
      if (!pending) {
        series.advance();
        pending = true;
        points = build();
      }
      requestAnimationFrame(loop);
    };
    __bench.onAction = (name) => {
      if (name === 'stream:on' && !streaming) {
        streaming = true;
        requestAnimationFrame(loop);
      } else if (name === 'stream:off') {
        streaming = false;
      }
    };
    // The chart measures its container first: ready once the line is drawn.
    const wait = () => {
      if (document.querySelector('[data-chart] svg path')) __bench.ready();
      else requestAnimationFrame(wait);
    };
    wait();
  });
  $effect(() => {
    points;
    if (pending) {
      pending = false;
      __bench.appFrame();
    }
  });
</script>

<Shell title="Line chart" detail="{series.ys.length} points">
  <div class="min-h-0 flex-1 p-4">
    <Chart.Container {config} class="aspect-auto h-full w-full">
      <LineChart
        data={points}
        x="x"
        y="y"
        series={[{ key: 'y', label: 'Value', color: 'var(--color-y)' }]}
        tooltipContext={false}
        highlight={false}
        padding={{ top: 16, right: 24, bottom: 24, left: 48 }}
        props={{ spline: { strokeWidth: 1.5 } }}
      />
    </Chart.Container>
  </div>
</Shell>
