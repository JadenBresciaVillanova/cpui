// The side-by-side page for Live Server: CPUI's WebAssembly build, shadcn-svelte and ECharts
// (Svelte) each in a pane at the benchmark's 1280×800, scaled to fit, with live numbers below and
// buttons that drive every pane. `npm run compare` is the native version, with CPU and memory.
//
// The panes share one tab, so running them together makes them compete for the same
// main thread. "One at a time" runs each in turn and lists the averages. The real measurements
// are `npm run bench`.

const params = new URLSearchParams(location.search);
const CPUI = 'cpui';

const FW = {
  cpui: { name: 'CPUI (WASM)', color: 'var(--series-1)', page: 'cpui' },
  'shadcn-svelte': { name: 'shadcn-svelte', color: 'var(--series-2)', page: 'svelte' },
  'echarts-svelte': { name: 'ECharts (Svelte)', color: 'var(--series-3)', page: 'echarts-svelte' },
};

const CPUI_BUILT = ' · WebAssembly in a canvas';
const SCENES = {
  components: {
    title: 'Components',
    fws: [CPUI, 'shadcn-svelte'],
    sizes: [6],
    built: {
      cpui: 'ui.button · ui.badge · ui.switch · ui.progress · ui.text_input · ui.card · ui.table',
      'shadcn-svelte': 'Button · Badge · Switch · Progress · Input · Card · Table (bits-ui + Tailwind)',
    },
    actions: [],
  },
  list: {
    title: 'Virtual list',
    fws: [CPUI, 'shadcn-svelte'],
    sizes: [1000, 10000, 100000, 1000000],
    built: {
      cpui: 'ui.list: the built-in virtual list',
      'shadcn-svelte': 'TanStack Virtual (Svelte) + shadcn-svelte Badge and styling',
    },
    actions: ['scroll'],
  },
  table: {
    title: 'Data table',
    fws: [CPUI, 'shadcn-svelte'],
    sizes: [1000, 10000, 100000, 1000000],
    built: {
      cpui: 'ui.table: sortable, virtualized, built in',
      'shadcn-svelte': 'shadcn-svelte Data Table: TanStack Table + TanStack Virtual + Table',
    },
    actions: ['scroll', 'sort'],
  },
  cards: {
    title: 'Dashboard cards',
    fws: [CPUI, 'shadcn-svelte'],
    sizes: [100, 1000, 5000],
    built: {
      cpui: 'ui.card with ui.progress, ui.switch, ui.badge, ui.button; ui.text_input filter',
      'shadcn-svelte': 'Card with Progress, Switch, Badge, Button; Input filter',
    },
    actions: ['scroll', 'update'],
  },
  chart: {
    title: 'Line chart',
    fws: [CPUI, 'echarts-svelte', 'shadcn-svelte'],
    sizes: [1000, 10000, 100000, 1000000],
    built: {
      cpui: 'Drawn on ui.custom_area: one batched Frame::stroke + text. CPUI has no chart widget.',
      'echarts-svelte': 'ECharts LineChart, canvas renderer, mounted in a Svelte component',
      'shadcn-svelte': 'shadcn-svelte Chart: Chart.Container around a LayerChart LineChart (SVG)',
    },
    actions: ['stream'],
  },
};

const SCROLL_MS = 5000;
const ACTIONS = {
  scroll: { label: `Auto-scroll ${SCROLL_MS / 1000} s`, on: 'scroll:on', off: 'scroll:off', timed: true },
  update: { label: 'Update every card', on: 'update:on', off: 'update:off', toggle: true },
  stream: { label: 'Stream data', on: 'stream:on', off: 'stream:off', toggle: true },
  sort: { label: 'Sort by amount', toggle: false },
};

// Each pane's numbers: a page in a tab can only see its frames and main thread.
const STATS = [
  { key: 'readyMs', label: 'Ready', fmt: (v) => (v == null ? '…' : `${v.toFixed(0)} ms`) },
  { key: 'fps', label: 'Browser frames', fmt: (v) => `${v.toFixed(0)} fps` },
  { key: 'updates', label: 'Updates rendered', fmt: (v) => `${v.toFixed(0)}/s` },
  { key: 'worstMs', label: 'Longest frame gap', fmt: (v) => `${v.toFixed(0)} ms` },
  { key: 'longTaskPct', label: 'Main thread blocked', fmt: (v) => `${v.toFixed(0)}%` },
  { key: 'memory', label: 'Holds', fmt: (_, l) => (l.wasmBytes ? `${(l.wasmBytes / 1048576).toFixed(0)} MB WASM` : `${l.domNodes.toLocaleString()} DOM nodes`) },
];

let scene = SCENES[params.get('scene')] ? params.get('scene') : 'components';
let size = Number(params.get('rows')) || SCENES[scene].sizes[0];
let mode = 'together';
const running = new Set();
let panes = [];
let turnRun = 0;

const $ = (id) => document.getElementById(id);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const bench = (pane) => pane.iframe?.contentWindow?.__bench;
const built = (fw) => (fw === CPUI ? SCENES[scene].built.cpui + CPUI_BUILT : SCENES[scene].built[fw]);

function renderTabs() {
  $('scenes').innerHTML = Object.entries(SCENES)
    .map(([id, s]) => `<button data-scene="${id}" aria-pressed="${id === scene}">${s.title}</button>`)
    .join('');
  const sizes = SCENES[scene].sizes;
  if (!sizes.includes(size)) size = sizes[0];
  $('size').innerHTML = sizes.map((n) => `<option value="${n}" ${n === size ? 'selected' : ''}>${n.toLocaleString()}</option>`).join('');
  $('size').disabled = sizes.length === 1;
  $('actions').innerHTML =
    SCENES[scene].actions.map((a) => `<button data-action="${a}" aria-pressed="${running.has(a)}">${ACTIONS[a].label}</button>`).join('') +
    '<button data-action="reload">Reload</button>';
  $('note').textContent =
    (mode === 'together'
      ? 'The browser panes share this tab’s main thread, so they slow each other down when they run together. For fair numbers use “One at a time”, or npm run bench.'
      : 'Each action runs in one app for 5 seconds while the others rest, then the next. The averages appear below.');
}

function renderPanes() {
  const { fws } = SCENES[scene];
  const host = $('panes');
  host.style.gridTemplateColumns = `repeat(${Math.min(fws.length, 2)}, minmax(0, 1fr))`;
  host.innerHTML = fws
    .map((fw) => {
      const body = `<div class="frame"><iframe title="${FW[fw].name}" src="${FW[fw].page}.html?scene=${scene}&rows=${size}&watch"></iframe></div>`;
      return `<article class="pane" data-fw="${fw}">
        <div class="pane-head"><div class="name"><span class="dot" style="background:${FW[fw].color}"></span>${FW[fw].name}</div>
        <div class="built">${built(fw)}</div></div>
        ${body}
        <div class="stats">${STATS.map((s) => `<div class="stat"><div class="k">${s.label}</div><div class="v" data-stat="${s.key}">–</div></div>`).join('')}</div>
      </article>`;
    })
    .join('');
  panes = [...host.querySelectorAll('.pane')].map((el) => ({ fw: el.dataset.fw, el, iframe: el.querySelector('iframe'), frame: el.querySelector('.frame') }));
  fit();
  running.clear();
  $('turns').hidden = true;
  history.replaceState(null, '', `?scene=${scene}&rows=${size}`);
}

/** Scales the 1280×800 pages down to the pane width, never up. */
function fit() {
  for (const p of panes) {
    const scale = Math.min(1, p.frame.clientWidth / 1280);
    p.iframe.style.left = `${Math.max(0, (p.frame.clientWidth - 1280) / 2)}px`;
    p.iframe.style.transform = `scale(${scale})`;
    p.frame.style.height = `${800 * scale}px`;
  }
}
addEventListener('resize', fit);

function showStats() {
  for (const p of panes) {
    const live = bench(p)?.live;
    if (live?.fps == null) continue;
    for (const s of STATS) p.el.querySelector(`[data-stat="${s.key}"]`).textContent = s.fmt(live[s.key] ?? 0, live);
  }
}
setInterval(showStats, 500);

async function ready(p) {
  for (let i = 0; i < 600 && !bench(p)?.isReady; i++) await sleep(100);
  return bench(p)?.isReady;
}

/** Starts or stops an action in one pane. */
function control(p, action, on) {
  bench(p)?.control(on ? action.on : action.off);
}

async function act(name) {
  const action = ACTIONS[name];
  if (name === 'sort') {
    $('status').textContent = 'Sorting…';
    const times = [];
    for (const p of panes) {
      await ready(p);
      const ms = await bench(p).act('sort');
      times.push(`${FW[p.fw].name} ${ms.toFixed(0)} ms`);
    }
    $('status').textContent = `Sort, data to screen: ${times.join(' · ')}`;
    return;
  }
  if (mode === 'together') {
    if (action.timed) {
      if (running.has(name)) return;
      running.add(name);
      renderTabs();
      for (const p of panes) control(p, action, true);
      await sleep(SCROLL_MS);
      for (const p of panes) control(p, action, false);
      running.delete(name);
      renderTabs();
      return;
    }
    const on = !running.has(name);
    on ? running.add(name) : running.delete(name);
    for (const p of panes) control(p, action, on);
    renderTabs();
    return;
  }
  // One at a time: 5 s each, the averages listed below.
  const run = ++turnRun;
  const rows = [];
  for (const p of panes) {
    if (run !== turnRun) return;
    await ready(p);
    $('status').textContent = `${action.label}: ${FW[p.fw].name}…`;
    control(p, action, true);
    await sleep(1000);
    const samples = [];
    for (let i = 0; i < 8; i++) {
      await sleep(500);
      samples.push({ ...bench(p).live });
    }
    control(p, action, false);
    const avg = (k) => samples.reduce((a, s) => a + (s[k] ?? 0), 0) / samples.length;
    rows.push({ fw: p.fw, frames: `${avg('fps').toFixed(0)} fps`, updates: `${avg('updates').toFixed(0)}/s`, worst: `${Math.max(...samples.map((s) => s.worstMs)).toFixed(0)} ms frame gap`, load: `${avg('longTaskPct').toFixed(0)}% main thread blocked` });
    await sleep(500);
  }
  $('status').textContent = '';
  const t = $('turns');
  t.hidden = false;
  t.innerHTML =
    `<h2>${action.label}, one at a time (${SCENES[scene].title}, ${size.toLocaleString()})</h2>` +
    '<table><tr><th>Framework</th><th>Frames</th><th>Updates rendered</th><th>Worst</th><th>Load</th></tr>' +
    rows.map((r) => `<tr><td><span class="dot" style="background:${FW[r.fw].color}"></span> ${FW[r.fw].name}</td><td>${r.frames}</td><td>${r.updates}</td><td>${r.worst}</td><td>${r.load}</td></tr>`).join('') +
    '</table><p class="status">A page sees its requestAnimationFrame rate and its main thread, not its CPU or memory. npm run compare shows those for native CPUI and each framework in its own Chrome; npm run bench measures them.</p>';
}

document.addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b) return;
  if (b.dataset.scene) {
    scene = b.dataset.scene;
    renderTabs();
    renderPanes();
  } else if (b.dataset.mode) {
    mode = b.dataset.mode;
    for (const x of document.querySelectorAll('#mode button')) x.setAttribute('aria-pressed', x === b);
    for (const name of running) for (const p of panes) control(p, ACTIONS[name], false);
    running.clear();
    renderTabs();
  } else if (b.dataset.action === 'reload') {
    renderPanes();
    renderTabs();
  } else if (b.dataset.action) {
    act(b.dataset.action);
  }
});
$('size').addEventListener('change', (e) => {
  size = Number(e.target.value);
  renderPanes();
  renderTabs();
});

renderTabs();
renderPanes();
