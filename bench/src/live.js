// The control page of `npm run compare`: picks the scene and size, drives every app, and shows the
// same live numbers for each, which scripts/compare.mjs measures from outside the apps.

const FW = {
  'cpui-native': { name: 'CPUI (native)', color: 'var(--series-1)' },
  'shadcn-svelte': { name: 'shadcn-svelte', color: 'var(--series-2)' },
  'echarts-svelte': { name: 'ECharts (Svelte)', color: 'var(--series-3)' },
};

// Past a million, each app needs gigabytes; compare.mjs doesn't start an app the free memory can't hold.
const HUGE = [5e6, 5e7, 5e8, 1e9, 5e9, 1e10];
const SCENES = {
  components: {
    title: 'Components',
    sizes: [6],
    actions: [],
    built: { 'cpui-native': 'ui.button, ui.badge, ui.switch, ui.progress, ui.text_input, ui.card, ui.table', 'shadcn-svelte': 'Button, Badge, Switch, Progress, Input, Card, Table' },
  },
  list: {
    title: 'Virtual list',
    sizes: [1000, 10000, 100000, 1000000, ...HUGE],
    actions: ['scroll'],
    built: { 'cpui-native': 'ui.list', 'shadcn-svelte': 'TanStack Virtual + shadcn-svelte styling' },
  },
  table: {
    title: 'Data table',
    sizes: [1000, 10000, 100000, 1000000, ...HUGE],
    actions: ['scroll', 'sort'],
    built: { 'cpui-native': 'ui.table', 'shadcn-svelte': 'Data Table: TanStack Table + Virtual' },
  },
  cards: {
    title: 'Dashboard cards',
    sizes: [100, 1000, 5000],
    actions: ['scroll', 'update'],
    built: { 'cpui-native': 'ui.card, ui.progress, ui.switch…', 'shadcn-svelte': 'Card, Progress, Switch, Badge, Button, Input' },
  },
  chart: {
    title: 'Line chart',
    sizes: [1000, 10000, 100000, 1000000, ...HUGE],
    actions: ['stream'],
    built: { 'cpui-native': 'drawn with Frame::stroke', 'echarts-svelte': 'ECharts canvas renderer in Svelte', 'shadcn-svelte': 'Chart: LayerChart (SVG)' },
  },
};

const RUN_MS = 5000;
const ACTIONS = {
  scroll: { label: `Auto-scroll ${RUN_MS / 1000} s`, timed: true },
  update: { label: 'Update every card', on: 'update:on', off: 'update:off' },
  stream: { label: 'Stream data', on: 'stream:on', off: 'stream:off' },
  sort: { label: 'Sort by amount' },
};

/** 5000000 → "5M"; smaller sizes in full. */
const short = (n) => (n >= 1e9 ? `${n / 1e9}B` : n >= 1e6 ? `${n / 1e6}M` : n.toLocaleString());
const num = (v, d = 0) => (v == null || !Number.isFinite(v) ? '–' : v.toLocaleString(undefined, { maximumFractionDigits: d, minimumFractionDigits: d }));
// The same fields for every app; the last two exist for one kind only.
const ROWS = [
  { label: 'Ready', sub: 'start to first frame with data', key: 'readyMs', fmt: (a) => `${num(a.readyMs)} ms`, better: 'lower' },
  { label: 'CPU', sub: 'all its processes, % of one core', key: 'cpuPct', fmt: (a) => `${num(a.cpuPct, 1)}%`, better: 'lower' },
  { label: 'Memory', sub: 'private, all its processes', key: 'memMb', fmt: (a) => `${num(a.memMb)} MB`, better: 'lower' },
  { label: 'Working set', sub: 'physical memory in use, shared pages included', key: 'wsMb', fmt: (a) => `${num(a.wsMb)} MB`, better: 'lower' },
  { label: 'Processes', sub: 'that make up the app', key: 'procs', fmt: (a) => num(a.procs) },
  { label: 'Updates/s', sub: 'CPUI: frames drawn · browser: framework renders', key: 'updates', fmt: (a) => `${num(a.updates)}/s` },
  { label: 'Frame time', sub: 'CPUI only: median · slowest in the last second', fmt: (a) => (a.id === 'cpui-native' ? (a.frameMs == null ? 'idle' : `${num(a.frameMs, 1)} · ${num(a.worstMs, 1)} ms`) : 'n/a') },
  { label: 'Main thread busy', sub: 'browser only: share of the page’s main thread', fmt: (a) => (a.id === 'cpui-native' ? 'n/a' : `${num(a.mainPct)}%`) },
];

const params = new URLSearchParams(location.search);
let scene = SCENES[params.get('scene')] ? params.get('scene') : 'components';
let size = Number(params.get('rows')) || SCENES[scene].sizes[Math.min(1, SCENES[scene].sizes.length - 1)];
let mode = 'together';
let busy = false;
const running = new Set();
let state = { apps: [] };

const $ = (id) => document.getElementById(id);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

async function send(body) {
  const res = await fetch('/api/command', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
  return res.json();
}

new EventSource('/api/stats').onmessage = (e) => {
  state = JSON.parse(e.data);
  render();
};

function renderControls() {
  $('scenes').innerHTML = Object.entries(SCENES)
    .map(([id, s]) => `<button data-scene="${id}" aria-pressed="${id === scene}">${s.title}</button>`)
    .join('');
  const sizes = SCENES[scene].sizes;
  $('size').innerHTML = sizes.map((n) => `<option value="${n}" ${n === size ? 'selected' : ''}>${short(n)}</option>`).join('');
  $('size').disabled = sizes.length === 1;
  $('actions').innerHTML =
    SCENES[scene].actions.map((a) => `<button data-action="${a}" aria-pressed="${running.has(a)}" ${busy && !running.has(a) ? 'disabled' : ''}>${ACTIONS[a].label}</button>`).join('') +
    '<button data-action="reload">Restart apps</button>';
  for (const b of document.querySelectorAll('#mode button')) b.setAttribute('aria-pressed', b.dataset.mode === mode);
}

function render() {
  const apps = state.apps ?? [];
  const status = state.scene !== scene ? 'Starting…' : state.status === 'ready' ? `${SCENES[scene].title}, ${short(size)} · apps shown at ${Math.round(state.zoom * 100)}% · ${state.refreshHz} Hz display` : state.status;
  if (!busy) $('status').textContent = status;
  let h = '<tr><th>Live, every 0.5 s</th>';
  for (const a of apps) h += `<th><span class="dot" style="background:${FW[a.id].color}"></span>${esc(a.name)}<span class="built">${esc(SCENES[scene].built[a.id] ?? '')}</span>${a.error ? `<span class="err">${esc(a.error.startsWith('not started') ? a.error : `failed: ${a.error}`)}</span>` : ''}</th>`;
  h += '</tr>';
  for (const row of ROWS) {
    const values = row.key ? apps.map((a) => a[row.key]).filter((v) => v != null && Number.isFinite(v)) : [];
    const best = row.better && values.length > 1 ? Math.min(...values) : null;
    h += `<tr><td>${row.label}<span class="sub">${row.sub}</span></td>`;
    for (const a of apps) {
      const text = a.error ? '–' : a.readyMs == null ? '…' : row.fmt(a);
      h += `<td class="v${best != null && a[row.key] === best ? ' best' : ''}">${text}</td>`;
    }
    h += '</tr>';
  }
  $('stats').innerHTML = h;
}

function open() {
  running.clear();
  $('turns').innerHTML = '';
  history.replaceState(null, '', `?scene=${scene}&rows=${size}`);
  send({ cmd: 'open', scene, rows: size });
  renderControls();
}

/** Samples one app's numbers every 500 ms for `ms`. */
async function sample(id, ms) {
  const out = [];
  for (let t = 0; t < ms; t += 500) {
    await sleep(500);
    const a = state.apps.find((x) => x.id === id);
    if (a) out.push({ ...a });
  }
  return out;
}

async function act(name) {
  const action = ACTIONS[name];
  const ids = state.apps.filter((a) => !a.error).map((a) => a.id);
  if (name === 'sort') {
    // One app at a time, so they don't compete for the CPU.
    busy = true;
    renderControls();
    const times = [];
    for (const id of ids) {
      $('status').textContent = `Sorting in ${FW[id].name}…`;
      const { results } = await send({ cmd: 'sort', app: id });
      const ms = results?.[id];
      times.push(`${FW[id].name} ${typeof ms === 'number' ? `${ms.toFixed(0)} ms` : 'failed'}`);
    }
    busy = false;
    renderControls();
    $('status').textContent = `Sort, data to screen: ${times.join(' · ')}`;
    return;
  }
  if (mode === 'together') {
    if (action.timed) {
      busy = true;
      running.add(name);
      renderControls();
      $('status').textContent = `${action.label} in every app…`;
      await send({ cmd: 'scroll', ms: RUN_MS });
      running.delete(name);
      busy = false;
      renderControls();
      return;
    }
    const on = !running.has(name);
    on ? running.add(name) : running.delete(name);
    renderControls();
    await send({ cmd: on ? action.on : action.off });
    return;
  }
  // One at a time: each app alone for the run, then the averages.
  busy = true;
  renderControls();
  const rows = [];
  for (const id of ids) {
    $('status').textContent = `${action.label}: ${FW[id].name} alone…`;
    const done = action.timed ? send({ cmd: 'scroll', ms: RUN_MS, app: id }) : send({ cmd: action.on, app: id });
    // Skip the first second, while it gets going.
    await sleep(1000);
    const samples = await sample(id, RUN_MS - 1500);
    if (action.timed) await done;
    else await send({ cmd: action.off, app: id });
    const avg = (k) => {
      const v = samples.map((s) => s[k]).filter((x) => x != null && Number.isFinite(x));
      return v.length ? v.reduce((a, b) => a + b, 0) / v.length : null;
    };
    const max = (k) => Math.max(...samples.map((s) => s[k] ?? 0));
    rows.push({ id, cpu: avg('cpuPct'), mem: max('memMb'), ws: max('wsMb'), updates: avg('updates'), frame: avg('frameMs'), worst: max('worstMs'), main: avg('mainPct') });
    await sleep(800);
  }
  busy = false;
  renderControls();
  $('status').textContent = '';
  const best = (k) => Math.min(...rows.map((r) => r[k]).filter((v) => v != null));
  const cell = (r, k, text) => `<td class="v${r[k] === best(k) && rows.length > 1 ? ' best' : ''}">${text}</td>`;
  $('turns').innerHTML =
    `<h2>${esc(action.label)}, one app at a time (${SCENES[scene].title}, ${short(size)})</h2>` +
    '<table><tr><th>App</th><th>CPU, all processes</th><th>Memory, peak</th><th>Working set, peak</th><th>Updates/s</th><th>CPUI frame time</th><th>Main thread busy</th></tr>' +
    rows
      .map(
        (r) =>
          `<tr><td><span class="dot" style="background:${FW[r.id].color}"></span>${FW[r.id].name}</td>` +
          cell(r, 'cpu', `${num(r.cpu, 1)}%`) +
          cell(r, 'mem', `${num(r.mem)} MB`) +
          cell(r, 'ws', `${num(r.ws)} MB`) +
          `<td class="v">${num(r.updates)}/s</td>` +
          `<td class="v">${r.id === 'cpui-native' ? `${num(r.frame, 1)} · ${num(r.worst, 1)} ms` : 'n/a'}</td>` +
          `<td class="v">${r.id === 'cpui-native' ? 'n/a' : `${num(r.main)}%`}</td></tr>`,
      )
      .join('') +
    '</table>';
}

document.addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b || b.disabled) return;
  if (b.dataset.scene) {
    scene = b.dataset.scene;
    const sizes = SCENES[scene].sizes;
    if (!sizes.includes(size)) size = sizes[Math.min(1, sizes.length - 1)];
    open();
  } else if (b.dataset.mode) {
    for (const name of running) if (ACTIONS[name].off) send({ cmd: ACTIONS[name].off });
    running.clear();
    mode = b.dataset.mode;
    renderControls();
  } else if (b.dataset.action === 'reload') {
    open();
  } else if (b.dataset.action) {
    act(b.dataset.action);
  }
});
$('size').addEventListener('change', (e) => {
  size = Number(e.target.value);
  open();
});

renderControls();
render();
open();
