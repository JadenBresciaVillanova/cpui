<!-- ECharts in a Svelte component, as svelte-echarts and most Svelte apps mount it: canvas
     renderer, imported piece by piece, animation, symbols and tooltip off as in the other charts. -->
<script>
  import { onMount } from 'svelte';
  import * as echarts from 'echarts/core';
  import { LineChart } from 'echarts/charts';
  import { GridComponent } from 'echarts/components';
  import { CanvasRenderer } from 'echarts/renderers';
  import Shell from './Shell.svelte';

  echarts.use([LineChart, GridComponent, CanvasRenderer]);

  let { data: series } = $props();
  let el = $state(null);

  onMount(() => {
    let chart;
    let pending = false;
    let streaming = false;
    let gone = false;
    const n = series.ys.length;
    const pairs = Array.from({ length: n }, () => [0, 0]);
    const points = () => {
      for (let i = 0; i < n; i++) {
        pairs[i][0] = series.first + i;
        pairs[i][1] = series.ys[i];
      }
      return pairs.slice();
    };
    // Canvas text does not wait for web fonts: load Inter first, as the DOM pages wait for it.
    Promise.all([document.fonts.load('400 12px Inter'), document.fonts.load('600 18px Inter')]).then(() => {
      if (gone) return;
      chart = echarts.init(el, null, { renderer: 'canvas' });
      chart.on('rendered', () => {
        __bench.ready();
        if (pending) {
          pending = false;
          __bench.appFrame();
        }
      });
      chart.setOption({
        animation: false,
        textStyle: { fontFamily: 'Inter' },
        grid: { left: 56, right: 24, top: 16, bottom: 32 },
        xAxis: { type: 'value', min: 'dataMin', max: 'dataMax', splitLine: { show: false }, axisLine: { show: false }, axisTick: { show: false } },
        yAxis: { type: 'value', scale: true, splitLine: { lineStyle: { color: '#e4e4e7' } } },
        series: [{ type: 'line', data: points(), showSymbol: false, symbol: 'none', silent: true, lineStyle: { width: 1.5, color: '#2563eb' } }],
      });
    });
    const loop = () => {
      if (!streaming || !chart) return;
      if (!pending) {
        series.advance();
        pending = true;
        chart.setOption({ series: [{ data: points() }] });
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
    const resize = () => chart?.resize();
    addEventListener('resize', resize);
    return () => {
      gone = true;
      removeEventListener('resize', resize);
      chart?.dispose();
    };
  });
</script>

<Shell title="Line chart" detail="{series.ys.length} points">
  <div class="min-h-0 flex-1 p-4"><div bind:this={el} class="h-full w-full"></div></div>
</Shell>
