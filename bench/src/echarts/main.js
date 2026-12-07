// The chart scene in ECharts: canvas renderer, imported piece by piece as ECharts recommends for
// a smaller bundle, with animation, symbols and tooltip off, as in the other chart scenes.

import { rows } from '../harness.js';
import '../index.css';
import * as echarts from 'echarts/core';
import { LineChart } from 'echarts/charts';
import { GridComponent } from 'echarts/components';
import { CanvasRenderer } from 'echarts/renderers';
import { makeSeries } from '../data.js';

echarts.use([LineChart, GridComponent, CanvasRenderer]);

const t0 = performance.now();
const series = makeSeries(rows);
__bench.mark('dataMs', performance.now() - t0);
document.getElementById('detail').textContent = `${rows} points`;

// Canvas text does not wait for web fonts: load Inter first, as the DOM pages wait for it.
await Promise.all([document.fonts.load('400 12px Inter'), document.fonts.load('600 18px Inter')]);

const n = series.ys.length;
const pairs = Array.from({ length: n }, () => [0, 0]);
const points = () => {
  for (let i = 0; i < n; i++) {
    pairs[i][0] = series.first + i;
    pairs[i][1] = series.ys[i];
  }
  return pairs.slice();
};

const chart = echarts.init(document.getElementById('chart'), null, { renderer: 'canvas' });
let pending = false;
let streaming = false;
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
  xAxis: {
    type: 'value',
    min: 'dataMin',
    max: 'dataMax',
    splitLine: { show: false },
    axisLine: { show: false },
    axisTick: { show: false },
  },
  yAxis: { type: 'value', scale: true, splitLine: { lineStyle: { color: '#e4e4e7' } } },
  series: [
    {
      type: 'line',
      data: points(),
      showSymbol: false,
      symbol: 'none',
      silent: true,
      lineStyle: { width: 1.5, color: '#2563eb' },
    },
  ],
});

// `stream:on`: advance and redraw each frame, once the previous update has been rendered.
const loop = () => {
  if (!streaming) return;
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
addEventListener('resize', () => chart.resize());
