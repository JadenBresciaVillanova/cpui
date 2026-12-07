// Runs one ECharts gallery example as the gallery does: ec.html?example=line-simple. Without
// ?example, lists them all.
//
// The example's code runs with the gallery's globals (myChart, echarts, $, ROOT_PATH, app); the
// option it leaves is set, as the gallery sets it. window.__chart reports to the harness: ready
// (rendered and animations finished), error, the time to that, and the merged option
// (myChart.getOption()), with functions as { $fn: source }, for the CPUI version to render.

import './determinism.js';
import * as echarts from 'echarts';
// The gallery loads echarts-stat as the global ecStat.
import ecStat from 'echarts-stat';
import { mount } from 'svelte';
import EChart from './EChart.svelte';

const sources = import.meta.glob('../vendor/echarts/examples/ts/*.ts', { query: '?example', import: 'default' });
const prefix = '../vendor/echarts/examples/ts/';
const params = new URLSearchParams(location.search);
const name = params.get('example');
const width = Number(params.get('width') ?? 800);
const height = Number(params.get('height') ?? 560);
// Without ?animate, animation is off: the final picture at once, the same on every load.
const still = !params.has('animate');
// The gallery's data files, served by the harness from charts/vendor/echarts.
const ROOT_PATH = new URL(params.get('root') ?? '/echarts-root', location.origin).href.replace(/\/$/, '');
const app = document.getElementById('app');
const t0 = performance.now();
const state = (window.__chart = { name, ready: false, error: null, readyMs: null, option: null, sets: 0 });

/** jQuery's $.get, $.getJSON, $.getScript and $.when, as the examples use them. */
function load(url, kind) {
  return fetch(url).then(async (r) => {
    if (!r.ok) throw new Error(`${url}: ${r.status}`);
    if (kind === 'json' || (!kind && /\.json(\?|$)/.test(url))) return r.json();
    return r.text();
  });
}
function request(promise, done) {
  const p = promise.then((v) => (done ? done(v) : v)).catch((e) => fail(e));
  const wrapped = promise;
  wrapped.done = (cb) => (promise.then(cb).catch(fail), wrapped);
  wrapped.fail = () => wrapped;
  wrapped.always = (cb) => (p.finally(cb), wrapped);
  return wrapped;
}
const $ = {
  get: (url, a, b, c) => request(load(url, typeof b === 'string' ? b : typeof c === 'string' ? c : undefined), typeof a === 'function' ? a : b),
  getJSON: (url, a, b) => request(load(url, 'json'), typeof a === 'function' ? a : b),
  getScript: (url, done) => request(load(url, 'text').then((code) => (0, eval)(code)), done),
  when: (...ps) => {
    const all = Promise.all(ps).then((vs) => vs.map((v) => [v]));
    return { done: (cb) => (all.then((vs) => cb(...vs)).catch(fail), undefined), then: (a, b) => all.then(a, b) };
  },
};

function fail(e) {
  state.error ??= String(e?.stack ?? e);
}
addEventListener('error', (e) => fail(e.error ?? e.message));
addEventListener('unhandledrejection', (e) => fail(e.reason));

/** JSON with functions as { $fn: source }, typed arrays as arrays, cycles left out. */
function serialize(value) {
  const seen = new WeakSet();
  return JSON.parse(
    JSON.stringify(value, function (key, v) {
      if (typeof v === 'function') return { $fn: String(v).slice(0, 2000) };
      if (ArrayBuffer.isView(v)) return Array.from(v);
      if (v instanceof Date) return { $date: v.getTime() };
      if (v && typeof v === 'object') {
        if (seen.has(v)) return undefined;
        seen.add(v);
      }
      return v;
    }),
  );
}

/** Ready once rendering has finished and nothing was set for a while. */
function watch(chart) {
  // The option as it is now, after the reader has zoomed or toggled: for live.html.
  state.current = () => serialize(chart.getOption());
  let last = performance.now();
  let finished = false;
  const set = chart.setOption.bind(chart);
  chart.setOption = (...a) => {
    state.sets++;
    if (still && a[0] && typeof a[0] === 'object' && !Array.isArray(a[0])) a[0] = { ...a[0], animation: false };
    last = performance.now();
    finished = false;
    return set(...a);
  };
  chart.on('finished', () => {
    finished = true;
  });
  const settle = () => {
    const idle = performance.now() - last;
    if (state.error) return;
    if (state.sets > 0 && finished && idle > 400) {
      state.readyMs = performance.now() - t0;
      try {
        state.option = serialize(chart.getOption());
      } catch (e) {
        fail(e);
      }
      state.ready = true;
      return;
    }
    if (performance.now() - t0 > 6000 && state.sets > 0) {
      // Still changing (timers, streaming): take it as it is now.
      state.readyMs = null;
      state.option = serialize(chart.getOption());
      state.ready = true;
      state.note = 'still updating';
      return;
    }
    setTimeout(settle, 100);
  };
  settle();
}

if (!name) {
  const names = Object.keys(sources).map((k) => k.slice(prefix.length, -'.ts'.length)).sort();
  app.innerHTML = `<div style="padding:24px"><h1 style="font-size:18px">ECharts examples (${names.length})</h1>${names.map((n) => `<a href="?example=${n}">${n}</a>`).join(' ')}</div>`;
} else if (!sources[`${prefix}${name}.ts`]) {
  state.error = `no example ${name}`;
} else {
  const code = await sources[`${prefix}${name}.ts`]();
  mount(EChart, {
    target: app,
    props: {
      width,
      height,
      run(myChart) {
        watch(myChart);
        try {
          const app = {};
          const run = new Function('myChart', 'echarts', '$', 'ROOT_PATH', 'app', 'ecStat', `var option;\n${code}\n;return option;`);
          const option = run(myChart, echarts, $, ROOT_PATH, app, ecStat);
          // As the gallery: the option the code leaves is set.
          if (option && typeof option === 'object') myChart.setOption(option, true);
        } catch (e) {
          fail(e);
        }
      },
    },
  });
}
