// The Svelte pages: shadcn-svelte (svelte.html) and ECharts in Svelte (echarts-svelte.html).

import { scene, rows } from '../harness.js';
import '../index.css';
import { mount } from 'svelte';
import { makeRows, makeSeries } from '../data.js';

const fw = document.documentElement.dataset.fw;
// Each scene is its own chunk, so a page downloads only the code of the scene it shows.
const scenes =
  fw === 'echarts-svelte'
    ? { chart: () => import('./EChart.svelte') }
    : {
        list: () => import('./List.svelte'),
        table: () => import('./Table.svelte'),
        cards: () => import('./Cards.svelte'),
        chart: () => import('./Chart.svelte'),
        components: () => import('./Components.svelte'),
        controls: () => import('./Controls.svelte'),
        more: () => import('./More.svelte'),
      };
const name = scenes[scene] ? scene : Object.keys(scenes)[0];
const { default: Scene } = await scenes[name]();

const t0 = performance.now();
const data = name === 'chart' ? makeSeries(rows) : makeRows(['components', 'controls', 'more'].includes(name) ? 6 : rows);
__bench.mark('dataMs', performance.now() - t0);

mount(Scene, { target: document.getElementById('root'), props: { data } });
