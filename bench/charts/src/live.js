// live.html: one ECharts gallery example twice, both interactive. On the left the real example
// in ec.html; on the right CPUI (bench/charts/live, built into live/pkg/ by
// scripts/chart-live.mjs) drawing the option the left one ended up with, from getOption().

const sources = import.meta.glob('../vendor/echarts/examples/ts/*.ts');
const prefix = '../vendor/echarts/examples/ts/';
const all = Object.keys(sources).map((k) => k.slice(prefix.length, -'.ts'.length)).sort();

const $ = (id) => document.getElementById(id);
const iframe = $('ec');
const input = $('name');
const errorEl = $('error');

// Mismatch per example from the last npm run charts:cpui, when there is one.
let timings = {};
try {
  const r = await fetch('./results/echarts/cpui/timings.json');
  if (r.ok) timings = await r.json();
} catch {}
$('names').innerHTML = all.map((n) => `<option value="${n}">`).join('');

function ordered() {
  const order = $('order').value;
  if (order === 'name') return all;
  const m = (n) => timings[n]?.mismatch ?? (order === 'worst' ? -1 : 2);
  return [...all].sort((a, b) => (order === 'worst' ? m(b) - m(a) : m(a) - m(b)));
}

// --- The CPUI side ---

const cpuiStat = $('cpui-stat');
let paints = [];
window.__live = {
  loaded(parseMs, error) {
    if (error) cpuiStat.textContent = `option not read: ${error}`;
    else cpuiStat.textContent = `option read in ${parseMs.toFixed(1)} ms`;
    paints = [];
  },
  painted(ms) {
    paints.push(ms);
    if (paints.length > 60) paints.shift();
    const sorted = [...paints].sort((a, b) => a - b);
    const median = sorted[sorted.length >> 1];
    cpuiStat.textContent = cpuiStat.textContent.replace(/ · paint.*$/, '') + ` · paint ${ms.toFixed(2)} ms (median ${median.toFixed(2)})`;
  },
};

async function font(name) {
  try {
    const r = await fetch(`/fonts/${name}`);
    return r.ok ? new Uint8Array(await r.arrayBuffer()) : new Uint8Array();
  } catch {
    return new Uint8Array();
  }
}

const base = new URL('./live/pkg/', location.href);
let cpui;
try {
  cpui = await import(/* @vite-ignore */ new URL('cpui_chart_live.js', base).href);
  await cpui.default({ module_or_path: new URL('cpui_chart_live_bg.wasm', base) });
  const [regular, bold] = await Promise.all([font('msyh.ttc'), font('msyhbd.ttc')]);
  if (!regular.length) cpuiStat.textContent = 'Microsoft YaHei not found: CPUI uses its own font';
  cpui.start(regular, bold);
} catch (e) {
  errorEl.textContent = `The CPUI module did not load (${e}). Run npm run charts:live, which builds it.`;
}

// --- The ECharts side, and passing its option across ---

let current = null;
let token = 0;

function show(name, push = true) {
  if (!all.includes(name)) {
    errorEl.textContent = name ? `No example ${name}.` : '';
    return;
  }
  errorEl.textContent = '';
  current = name;
  input.value = name;
  if (push) history.replaceState(null, '', `?example=${encodeURIComponent(name)}`);
  const t = timings[name];
  const m = t?.mismatch;
  const cls = m == null ? '' : m < 0.02 ? 'good' : m < 0.1 ? 'ok' : 'bad';
  $('match').innerHTML = m == null ? '' : `static render: <span class="${cls}">${(m * 100).toFixed(2)}% of pixels differ</span>`;
  $('ec-stat').textContent = 'loading…';
  iframe.src = `./ec.html?example=${encodeURIComponent(name)}`;
  const mine = ++token;
  const started = performance.now();
  const poll = () => {
    if (mine !== token) return;
    const state = iframe.contentWindow?.__chart;
    if (state?.name === name && state.error) {
      $('ec-stat').textContent = 'failed';
      errorEl.textContent = `ECharts: ${state.error}`;
      return;
    }
    if (state?.name === name && state.ready) {
      $('ec-stat').textContent = state.readyMs == null ? `ready (${state.note ?? ''})` : `ready in ${state.readyMs.toFixed(0)} ms`;
      cpui?.load(JSON.stringify(state.option));
      return;
    }
    if (performance.now() - started > 20000) {
      $('ec-stat').textContent = 'timed out';
      return;
    }
    setTimeout(poll, 100);
  };
  poll();
}

function step(d) {
  const list = ordered();
  const i = list.indexOf(current);
  show(list[(i + d + list.length) % list.length]);
}

$('prev').onclick = () => step(-1);
$('next').onclick = () => step(1);
$('reload').onclick = () => current && show(current);
$('sync').onclick = () => {
  const state = iframe.contentWindow?.__chart;
  if (state?.current) cpui?.load(JSON.stringify(state.current()));
};
input.addEventListener('change', () => show(input.value.trim()));
input.addEventListener('keydown', (e) => e.key === 'Enter' && show(input.value.trim()));
addEventListener('keydown', (e) => {
  if (e.target !== document.body) return;
  if (e.key === 'j') step(1);
  if (e.key === 'k') step(-1);
});

show(new URLSearchParams(location.search).get('example') ?? 'line-simple', false);
