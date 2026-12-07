// Runs one LayerChart docs example as its docs page does: lc.html?example=LineChart/basic.
// Without ?example, lists them all.
//
// window.__chart reports to the harness: ready, error, the time to its first frame, and the
// data the example exports, with dates as { $date: ms }, for the CPUI version to use.

import './determinism.js';
import './app.css';
import { mount } from 'svelte';
import Host from './Host.svelte';

const examples = import.meta.glob('../vendor/layerchart/examples/components/*/*.svelte');
const prefix = '../vendor/layerchart/examples/components/';
const params = new URLSearchParams(location.search);
const name = params.get('example');
const width = Number(params.get('width') ?? 800);
const app = document.getElementById('app');
const t0 = performance.now();

const state = (window.__chart = { name, ready: false, error: null, readyMs: null, data: null, exports: [] });

/** JSON with dates as { $date: ms }; functions and cycles left out. */
function serialize(value) {
  const seen = new WeakSet();
  return JSON.parse(
    JSON.stringify(value, function (key, v) {
      const raw = this[key];
      if (raw instanceof Date) return { $date: raw.getTime() };
      if (typeof v === 'function') return undefined;
      if (v && typeof v === 'object') {
        if (seen.has(v)) return undefined;
        seen.add(v);
      }
      return v;
    }),
  );
}

const afterPaint = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));

if (!name) {
  const names = Object.keys(examples).map((k) => k.slice(prefix.length, -'.svelte'.length));
  const groups = Object.groupBy(names, (n) => n.split('/')[0]);
  app.innerHTML =
    `<div class="p-6 text-sm"><h1 class="text-lg font-semibold mb-4">LayerChart examples (${names.length})</h1>` +
    Object.entries(groups)
      .map(([g, list]) => `<h2 class="font-semibold mt-4">${g}</h2><div class="flex flex-wrap gap-x-3">${list.map((n) => `<a class="text-primary" href="?example=${n}">${n.split('/')[1]}</a>`).join('')}</div>`)
      .join('') +
    '</div>';
} else {
  const load = examples[`${prefix}${name}.svelte`];
  if (!load) {
    state.error = `no example ${name}`;
  } else {
    try {
      const mod = await load();
      mount(Host, {
        target: app,
        props: {
          component: mod.default,
          width,
          onerror(e) {
            state.error = String(e?.stack ?? e);
          },
          async onready(ref) {
            await afterPaint();
            state.readyMs = performance.now() - t0;
            try {
              state.exports = Object.keys(ref ?? {});
              state.data = ref?.data === undefined ? null : serialize(ref.data);
            } catch (e) {
              state.error = `exports: ${e}`;
            }
            state.ready = true;
          },
        },
      });
    } catch (e) {
      state.error = String(e?.stack ?? e);
    }
  }
}
