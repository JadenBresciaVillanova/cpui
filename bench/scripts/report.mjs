// Turns benchmark results into one self-contained HTML page (data embedded, no dependencies):
// headline comparisons, a chart per metric across row counts, every number in tables, the
// failures, and how it was measured.
//
//   npm run report                     from results/latest.json
//   npm run report -- results/run-….json

import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export function writeReport(data, file) {
  writeFileSync(file, page(data));
}

function page(data) {
  const json = JSON.stringify(data).replace(/</g, '\\u003c');
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>CPUI vs shadcn-svelte vs ECharts: benchmark report</title>
<style>${CSS}</style>
</head>
<body class="viz-root">
<main id="app"></main>
<div id="tip" class="tip" hidden></div>
<script>const DATA = ${json};</script>
<script>${CLIENT}</script>
</body>
</html>`;
}

const CSS = `
.viz-root {
  color-scheme: light;
  --surface-0: #fafafa; --surface-1: #ffffff; --border: #e4e4e7; --grid: #ededee;
  --text-primary: #191919; --text-secondary: #666666; --text-tertiary: #8a8a8a;
  --series-1: #257de0; --series-2: #f47230; --series-3: #00b894;
  --series-4: #f2a600; --series-5: #ee7fac; --series-6: #008a17;
  --good-bg: #e8f5ec; --bad-bg: #fdecec;
}
@media (prefers-color-scheme: dark) {
  .viz-root {
    color-scheme: dark;
    --surface-0: #111111; --surface-1: #191919; --border: #2e2e2e; --grid: #262626;
    --text-primary: #efefef; --text-secondary: #9c9c9c; --text-tertiary: #7a7a7a;
    --series-1: #338ced; --series-2: #e76624; --series-3: #00a888;
    --series-4: #d28e05; --series-5: #e24d8b; --series-6: #0aac23;
    --good-bg: #16261b; --bad-bg: #2b1717;
  }
}
* { box-sizing: border-box; }
body { margin: 0; background: var(--surface-0); color: var(--text-primary); font: 14px/1.5 Inter, system-ui, -apple-system, "Segoe UI", sans-serif; }
main { max-width: 1240px; margin: 0 auto; padding: 32px 24px 64px; }
h1 { font-size: 26px; margin: 0 0 4px; letter-spacing: -0.01em; }
h2 { font-size: 20px; margin: 40px 0 4px; }
h3 { font-size: 14px; margin: 0 0 2px; }
p, li { color: var(--text-secondary); }
.env { color: var(--text-secondary); margin: 0 0 24px; }
.legend { display: flex; gap: 18px; margin: 12px 0 4px; flex-wrap: wrap; }
.legend span { display: inline-flex; align-items: center; gap: 6px; color: var(--text-primary); }
.headlines { display: grid; grid-template-columns: repeat(auto-fill, minmax(360px, 1fr)); gap: 12px; margin-top: 16px; }
.headline { background: var(--surface-1); border: 1px solid var(--border); border-radius: 10px; padding: 14px 16px; }
.headline ul { margin: 6px 0 0; padding-left: 18px; }
.headline li { margin: 2px 0; color: var(--text-primary); }
.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(380px, 1fr)); gap: 12px; margin-top: 12px; }
.card { background: var(--surface-1); border: 1px solid var(--border); border-radius: 10px; padding: 14px 16px 8px; }
.card .sub { color: var(--text-secondary); font-size: 12px; margin: 0 0 6px; }
svg text { fill: var(--text-secondary); font-size: 11px; }
svg .label { fill: var(--text-primary); font-size: 11px; }
table { border-collapse: collapse; width: 100%; background: var(--surface-1); border: 1px solid var(--border); border-radius: 10px; overflow: hidden; margin-top: 12px; font-size: 13px; }
th, td { padding: 7px 10px; border-bottom: 1px solid var(--border); text-align: right; vertical-align: top; white-space: nowrap; }
th:first-child, td:first-child { text-align: left; white-space: normal; }
th { color: var(--text-secondary); font-weight: 600; background: var(--surface-0); }
td .fw { display: block; }
td .win { font-weight: 700; }
td .ratio { color: var(--text-tertiary); font-size: 12px; }
td.fail, span.fail { color: var(--text-secondary); }
.swatch { display: inline-block; width: 10px; height: 10px; border-radius: 3px; }
.tip { position: fixed; pointer-events: none; z-index: 10; background: var(--surface-1); border: 1px solid var(--border); border-radius: 8px; padding: 8px 10px; font-size: 12px; box-shadow: 0 4px 16px rgba(0,0,0,.12); min-width: 160px; }
.tip b { display: block; margin-bottom: 4px; }
.tip div { display: flex; align-items: center; gap: 6px; justify-content: space-between; }
.tip div span:first-child { display: inline-flex; align-items: center; gap: 6px; }
details { margin-top: 12px; }
summary { cursor: pointer; color: var(--text-secondary); }
code { background: var(--surface-1); border: 1px solid var(--border); border-radius: 4px; padding: 0 4px; font-size: 12px; }
`;

// The page's script: runs in the browser on DATA.
const CLIENT = String.raw`
// The main comparison takes the first three colors; the optional browser variants the next three.
const FW = {
  'cpui-native': { name: 'CPUI (native)', color: 'var(--series-1)', shape: 'circle', native: true },
  'shadcn-svelte': { name: 'shadcn-svelte', color: 'var(--series-2)', shape: 'square' },
  'echarts-svelte': { name: 'ECharts (Svelte)', color: 'var(--series-3)', shape: 'triangle' },
  cpui: { name: 'CPUI (WASM)', color: 'var(--series-4)', shape: 'circle' },
  shadcn: { name: 'shadcn/ui (React)', color: 'var(--series-5)', shape: 'square' },
  echarts: { name: 'ECharts (JS)', color: 'var(--series-6)', shape: 'triangle' },
};
// What the others are compared with: native CPUI when it ran, else CPUI in the browser.
const REF = DATA.results.some((r) => r.fw === 'cpui-native') ? 'cpui-native' : 'cpui';
const REF_NAME = FW[REF].name;
const SCENES = {
  list: { title: 'Virtual list', unit: 'rows', what: 'A virtualized list of rows (id, name, email, status badge, amount). shadcn-svelte uses TanStack Virtual for Svelte, as its docs suggest; CPUI its built-in list.' },
  table: { title: 'Data table', unit: 'rows', what: 'A sortable 5-column table, virtualized. shadcn-svelte uses its data table (TanStack Table) with TanStack Virtual; CPUI its built-in table.' },
  cards: { title: 'Dashboard cards', unit: 'cards', what: 'Cards with title, badge, description, progress bar, switch and button, 3 per row, not virtualized, with a filter input. shadcn-svelte’s Card, Badge, Progress, Switch, Button and Input; CPUI’s built-in widgets.' },
  chart: { title: 'Line chart', unit: 'points', what: 'A streaming line chart: each update drops the oldest 1% of points and adds as many. CPUI draws the line itself (one batched stroke); ECharts uses its canvas renderer inside a Svelte component; shadcn-svelte its chart (LayerChart, SVG).' },
};

const median = (xs) => { const s = xs.filter((x) => x != null && Number.isFinite(x)).sort((a, b) => a - b); if (!s.length) return null; const m = s.length >> 1; return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2; };
const get = (o, path) => path.split('.').reduce((v, k) => (v == null ? v : v[k]), o);

const results = DATA.results;
const blank = median(results.filter((r) => r.fw === 'blank' && r.status === 'ok').map((r) => get(r, 'memory.afterLoad.totalMb')));
const blankAll = median(results.filter((r) => r.fw === 'blank' && r.status === 'ok').map((r) => get(r, 'memory.afterLoad.allMb')));
const over = (v, base) => (v == null || base == null ? v : Math.max(0, v - base));
const browserOnly = (r, v) => (FW[r.fw]?.native ? null : v);

// Every metric: what it is, how to read it, and where it comes from in a run.
const METRICS = [
  { id: 'ready', label: 'Time to content', unit: 'ms', better: 'lower', get: (r) => r.load?.readyMs, about: 'From starting the app (launching the process, or navigating the tab) to the first frame showing the data, fonts loaded. Includes loading, compiling and data generation.' },
  { id: 'data', label: 'Data generation', unit: 'ms', better: 'lower', get: (r) => r.load?.dataMs, about: 'Generating the identical rows: native Rust, Rust in WASM, or JavaScript.' },
  { id: 'loadCpu', label: 'CPU to load', unit: 'ms', better: 'lower', get: (r) => r.load?.cpuMs?.total, about: 'CPU time of the app’s processes from start to content: the native process, or every Chrome process.' },
  { id: 'download', label: 'Download (gzip)', unit: 'KB', better: 'lower', get: (r) => r.load?.gzipBytes / 1024, about: 'Native: the executable, fonts included. Browser: everything the page loaded (HTML, JS, CSS, WASM, fonts), not the browser. gzip-compressed.' },
  { id: 'mem', label: 'Memory, whole app', unit: 'MB', better: 'lower', get: (r) => r.memory?.afterLoad?.allMb, about: 'Private memory of every process of the app while idle after load: the native process, or every Chrome process (browser, renderer, GPU, utilities; ' + (blankAll ?? 0).toFixed(0) + ' MB for a blank page).' },
  { id: 'peak', label: 'Peak memory, whole app', unit: 'MB', better: 'lower', get: (r) => r.memory?.peak?.peakAllMb, about: 'The highest private memory of all the app’s processes during the whole run.' },
  { id: 'ws', label: 'Working set, whole app', unit: 'MB', better: 'lower', get: (r) => r.memory?.afterLoad?.allWsMb, about: 'Physical memory in use, shared pages included: code, fonts, and the window’s pixel buffer, which private memory leaves out. Shared pages count once per Chrome process.' },
  { id: 'memPage', label: 'Memory the page adds to Chrome', unit: 'MB', better: 'lower', get: (r) => browserOnly(r, over(r.memory?.afterLoad?.totalMb, blank)), about: 'Browser pages only: private memory of renderer + GPU while idle, minus a blank page’s (' + (blank ?? 0).toFixed(0) + ' MB). What one more tab with this page costs.' },
  { id: 'heap', label: 'JS heap + WASM memory', unit: 'MB', better: 'lower', get: (r) => browserOnly(r, (r.memory?.jsHeapMb ?? 0) + (r.memory?.wasmMb ?? 0)), about: 'Browser pages only: the JavaScript heap in use plus the WASM linear memory, after load.' },
  { id: 'idleCpu', label: 'CPU while idle (3 s)', unit: 'ms', better: 'lower', get: (r) => r.phases?.idle?.cpuMs?.total, about: 'CPU time of the app’s processes over 3 seconds of no input.' },
  { id: 'scrollCpu', label: 'CPU while scrolling', unit: '%', better: 'lower', scenes: ['list', 'table', 'cards'], get: (r) => r.phases?.scroll?.cpuPct, about: '120 wheel events of 120 px at about 60 per second. CPU time of the app’s processes as a share of one core.' },
  { id: 'scrollMain', label: 'Main thread while scrolling', unit: 'ms', better: 'lower', scenes: ['list', 'table', 'cards'], get: (r) => r.phases?.scroll?.mainThreadMs, about: 'Browser pages only: time the page\'s main thread was busy during the scroll (DevTools TaskDuration).' },
  { id: 'scrollDrop', label: 'Dropped frames, scrolling', unit: '%', better: 'lower', scenes: ['list', 'table', 'cards'], get: (r) => r.phases?.scroll?.frames?.droppedPct, about: 'Display refreshes missed during the scroll. Native: frames that took longer than a refresh. Browser: gaps between requestAnimationFrame callbacks.' },
  { id: 'scrollLat', label: 'Scroll latency, p95', unit: 'ms', better: 'lower', scenes: ['list', 'table', 'cards'], get: (r) => r.phases?.scroll?.latency?.p95, about: 'From a wheel event to the end of the frame that shows it; 95th percentile.' },
  { id: 'jumpCpu', label: 'CPU on 3000 px jumps', unit: '%', better: 'lower', scenes: ['list', 'table', 'cards'], get: (r) => r.phases?.jump?.cpuPct, about: '30 wheel events of 3000 px: rows that were never built must appear at once.' },
  { id: 'jumpLat', label: 'Jump latency, p95', unit: 'ms', better: 'lower', scenes: ['list', 'table', 'cards'], get: (r) => r.phases?.jump?.latency?.p95, about: 'From a 3000 px wheel event to the end of the next frame; 95th percentile.' },
  { id: 'sort', label: 'Sort, median', unit: 'ms', better: 'lower', scenes: ['table'], get: (r) => r.phases?.sort?.sortMs?.p50, about: 'Sorting by Amount (alternating up and down) until the sorted rows are rendered.' },
  { id: 'updFps', label: 'Updates per second, all cards changing', unit: '/s', better: 'higher', scenes: ['cards'], get: (r) => r.phases?.update?.appFps, about: 'Every card\'s progress bar changes each update; the next update starts once the previous one rendered.' },
  { id: 'updCpu', label: 'CPU while updating', unit: '%', better: 'lower', scenes: ['cards'], get: (r) => r.phases?.update?.cpuPct, about: 'CPU time of the app’s processes during the update storm, as a share of one core.' },
  { id: 'updCost', label: 'CPU per update', unit: 'ms', better: 'lower', scenes: ['cards'], get: (r) => r.phases?.update && r.phases.update.appFrames ? r.phases.update.cpuMs.total / r.phases.update.appFrames : null, about: 'CPU time divided by updates rendered: the cost of one full update.' },
  { id: 'typeLat', label: 'Typing latency, p95', unit: 'ms', better: 'lower', scenes: ['cards'], get: (r) => r.phases?.typing?.latency?.p95, about: 'From a key press in the filter to the end of the next frame (each key re-filters every card).' },
  { id: 'streamFps', label: 'Updates per second, streaming', unit: '/s', better: 'higher', scenes: ['chart'], get: (r) => r.phases?.stream?.appFps, about: 'Chart redraws with new data per second; capped by the display refresh.' },
  { id: 'streamCpu', label: 'CPU while streaming', unit: '%', better: 'lower', scenes: ['chart'], get: (r) => r.phases?.stream?.cpuPct, about: 'CPU time of the app’s processes during 5 s of streaming, as a share of one core.' },
  { id: 'streamCost', label: 'CPU per chart update', unit: 'ms', better: 'lower', scenes: ['chart'], get: (r) => r.phases?.stream && r.phases.stream.appFrames ? r.phases.stream.cpuMs.total / r.phases.stream.appFrames : null, about: 'CPU time divided by chart updates rendered.' },
  { id: 'streamDrop', label: 'Dropped frames, streaming', unit: '%', better: 'lower', scenes: ['chart'], get: (r) => r.phases?.stream?.frames?.droppedPct, about: 'Display refreshes missed while streaming.' },
];
const CHARTED = { list: ['ready', 'mem', 'scrollCpu', 'scrollDrop', 'jumpLat', 'download'], table: ['ready', 'mem', 'sort', 'scrollCpu', 'jumpLat', 'peak'], cards: ['ready', 'mem', 'updFps', 'updCost', 'typeLat', 'scrollCpu'], chart: ['ready', 'mem', 'streamFps', 'streamCost', 'streamCpu', 'peak'] };
const HEADLINE = { list: ['ready', 'mem', 'scrollCpu', 'jumpLat'], table: ['ready', 'mem', 'sort', 'scrollCpu'], cards: ['ready', 'mem', 'updCost', 'typeLat'], chart: ['ready', 'mem', 'streamFps', 'streamCost'] };

// Group runs: scene -> rows -> fw -> [runs].
const groups = {};
for (const r of results) {
  if (r.fw === 'blank') continue;
  ((groups[r.scene] ??= {})[r.rows] ??= {})[r.fw] ??= [];
  groups[r.scene][r.rows][r.fw].push(r);
}
const cell = (scene, rows, fw, metric) => {
  const runs = groups[scene]?.[rows]?.[fw] ?? [];
  const ok = runs.filter((r) => r.status === 'ok');
  const vals = ok.map(metric.get).filter((v) => v != null && Number.isFinite(v));
  const failed = runs.filter((r) => r.status !== 'ok');
  return { value: median(vals), min: vals.length ? Math.min(...vals) : null, max: vals.length ? Math.max(...vals) : null, n: vals.length, runs: runs.length, failed };
};

const fmt = (v, unit) => {
  if (v == null) return '–';
  const d = Math.abs(v) >= 100 ? 0 : Math.abs(v) >= 10 ? 1 : 2;
  return v.toLocaleString(undefined, { maximumFractionDigits: d, minimumFractionDigits: 0 }) + (unit === '%' ? '%' : unit === '/s' ? '/s' : ' ' + unit);
};
const sizeLabel = (n) => (n >= 1e6 ? n / 1e6 + 'M' : n >= 1e3 ? n / 1e3 + 'k' : String(n));
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

/** "CPUI 2.3× faster" style comparison of two values. */
function compare(metric, a, b) {
  if (a == null || b == null || a <= 0 || b <= 0) return null;
  const aWins = metric.better === 'lower' ? a < b : a > b;
  const ratio = Math.max(a, b) / Math.min(a, b);
  return { aWins, ratio };
}

const marker = (shape, x, y, color, r = 4.5) => {
  if (shape === 'square') return '<rect x="' + (x - r) + '" y="' + (y - r) + '" width="' + 2 * r + '" height="' + 2 * r + '" rx="1.5" fill="' + color + '" stroke="var(--surface-1)" stroke-width="2"/>';
  if (shape === 'triangle') return '<path d="M' + x + ' ' + (y - r - 1) + 'L' + (x + r + 1) + ' ' + (y + r) + 'L' + (x - r - 1) + ' ' + (y + r) + 'Z" fill="' + color + '" stroke="var(--surface-1)" stroke-width="2" stroke-linejoin="round"/>';
  return '<circle cx="' + x + '" cy="' + y + '" r="' + r + '" fill="' + color + '" stroke="var(--surface-1)" stroke-width="2"/>';
};
const swatchSvg = (fw) => '<svg width="14" height="14" viewBox="0 0 14 14">' + marker(FW[fw].shape, 7, 7, FW[fw].color, 4.5) + '</svg>';

function niceMax(v) {
  if (!(v > 0)) return 1;
  const p = 10 ** Math.floor(Math.log10(v));
  for (const m of [1, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10]) if (m * p >= v) return m * p;
  return 10 * p;
}

const tips = [];
function chart(scene, metric, sizes, fws) {
  const W = 380, H = 200, L = 46, R = 74, T = 10, B = 26;
  const pw = W - L - R, ph = H - T - B;
  const data = fws.map((fw) => ({ fw, points: sizes.map((n) => ({ n, ...cell(scene, n, fw, metric) })) }));
  const top = niceMax(Math.max(0, ...data.flatMap((d) => d.points.map((p) => p.value ?? 0))) * 1.05);
  const x = (i) => L + (sizes.length === 1 ? pw / 2 : (i / (sizes.length - 1)) * pw);
  const y = (v) => T + ph - (v / top) * ph;
  let s = '<svg viewBox="0 0 ' + W + ' ' + H + '" width="100%" role="img" aria-label="' + esc(metric.label) + '">';
  for (let k = 0; k <= 4; k++) {
    const v = (top / 4) * k, yy = Math.round(y(v)) + 0.5;
    s += '<line x1="' + L + '" x2="' + (L + pw) + '" y1="' + yy + '" y2="' + yy + '" stroke="var(--grid)"/>';
    s += '<text x="' + (L - 6) + '" y="' + (yy + 4) + '" text-anchor="end">' + fmt(v, '').trim() + '</text>';
  }
  sizes.forEach((n, i) => (s += '<text x="' + x(i) + '" y="' + (H - 8) + '" text-anchor="middle">' + sizeLabel(n) + '</text>'));
  // Lines with gaps where a run failed, then markers, then direct labels at the last point.
  const labels = [];
  for (const d of data) {
    const f = FW[d.fw];
    let path = '', pen = false;
    d.points.forEach((p, i) => {
      if (p.value == null) { pen = false; return; }
      path += (pen ? 'L' : 'M') + x(i) + ' ' + y(p.value);
      pen = true;
    });
    s += '<path d="' + path + '" fill="none" stroke="' + f.color + '" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>';
    d.points.forEach((p, i) => {
      if (p.value != null) s += marker(f.shape, x(i), y(p.value), f.color);
      else if (p.failed.length) s += '<text class="label" x="' + x(i) + '" y="' + (T + 12) + '" text-anchor="middle">✕ ' + f.name.split('/')[0] + '</text>';
    });
    const last = [...d.points.keys()].reverse().find((i) => d.points[i].value != null);
    if (last != null) labels.push({ y: y(d.points[last].value), x: x(last), text: f.name });
  }
  // Keep direct labels 13 px apart.
  labels.sort((a, b) => a.y - b.y);
  for (let i = 1; i < labels.length; i++) labels[i].y = Math.max(labels[i].y, labels[i - 1].y + 13);
  for (const l of labels) s += '<text class="label" x="' + (L + pw + 8) + '" y="' + (l.y + 4) + '">' + esc(l.text) + '</text>';
  // Hover columns.
  sizes.forEach((n, i) => {
    const id = tips.length;
    tips.push({ title: sizeLabel(n) + ' ' + SCENES[scene].unit + ' · ' + metric.label, rows: data.map((d) => ({ fw: d.fw, p: d.points[i] })), metric });
    const w = sizes.length === 1 ? pw : pw / (sizes.length - 1);
    s += '<rect class="hit" data-tip="' + id + '" data-x="' + x(i) + '" x="' + (x(i) - w / 2) + '" y="' + T + '" width="' + w + '" height="' + ph + '" fill="transparent"/>';
  });
  s += '<line class="cross" x1="0" x2="0" y1="' + T + '" y2="' + (T + ph) + '" stroke="var(--text-tertiary)" stroke-dasharray="3 3" visibility="hidden"/>';
  return s + '</svg>';
}

function sceneTable(scene, sizes, fws, metrics) {
  let h = '<table><tr><th>Metric</th>' + sizes.map((n) => '<th>' + n.toLocaleString() + ' ' + SCENES[scene].unit + '</th>').join('') + '</tr>';
  for (const m of metrics) {
    h += '<tr><td><b>' + esc(m.label) + '</b><br><span class="ratio">' + (m.better === 'lower' ? 'lower is better' : 'higher is better') + '</span></td>';
    for (const n of sizes) {
      const cells = fws.map((fw) => ({ fw, ...cell(scene, n, fw, m) }));
      const valid = cells.filter((c) => c.value != null);
      const best = valid.length > 1 ? (m.better === 'lower' ? Math.min(...valid.map((c) => c.value)) : Math.max(...valid.map((c) => c.value))) : null;
      h += '<td>';
      for (const c of cells) {
        const name = FW[c.fw].name;
        if (c.value == null) {
          h += '<span class="fw fail">' + name + ': ' + (c.failed.length ? c.failed[0].status : '–') + '</span>';
          continue;
        }
        const range = c.n > 1 && c.max !== c.min ? ' <span class="ratio">(' + fmt(c.min, '').trim() + '–' + fmt(c.max, '').trim() + ')</span>' : '';
        h += '<span class="fw' + (c.value === best ? ' win' : '') + '">' + name + ': ' + fmt(c.value, m.unit) + range + '</span>';
      }
      const cp = cells.find((c) => c.fw === REF);
      for (const c of cells) {
        if (!cp || c.fw === REF) continue;
        const k = compare(m, cp.value, c.value);
        if (k && k.ratio >= 1.05) h += '<span class="fw ratio">' + (k.aWins ? REF_NAME : FW[c.fw].name) + ' ' + k.ratio.toFixed(1) + '× better' + (cells.length > 2 ? ' vs ' + (k.aWins ? FW[c.fw].name : REF_NAME) : '') + '</span>';
      }
      h += '</td>';
    }
    h += '</tr>';
  }
  return h + '</table>';
}

function headlines() {
  let h = '<div class="headlines">';
  for (const [scene, info] of Object.entries(SCENES)) {
    const bySize = groups[scene];
    if (!bySize) continue;
    const sizes = Object.keys(bySize).map(Number).sort((a, b) => a - b);
    const fws = Object.keys(FW).filter((fw) => sizes.some((n) => bySize[n][fw]));
    h += '<div class="headline"><h3>' + info.title + '</h3><ul>';
    for (const other of fws.filter((f) => f !== REF)) {
      // The largest size where both finished.
      const n = [...sizes].reverse().find((s) => cell(scene, s, REF, METRICS[0]).value != null && cell(scene, s, other, METRICS[0]).value != null);
      if (n != null) {
        const parts = [];
        for (const id of HEADLINE[scene]) {
          const m = METRICS.find((x) => x.id === id);
          const k = compare(m, cell(scene, n, REF, m).value, cell(scene, n, other, m).value);
          if (!k) continue;
          parts.push(k.ratio < 1.1 ? 'about even on ' + m.label.toLowerCase() : (k.aWins ? '<b>' + REF_NAME + '</b>' : '<b>' + FW[other].name + '</b>') + ' ' + k.ratio.toFixed(1) + '× better on ' + m.label.toLowerCase());
        }
        h += '<li>vs ' + FW[other].name + ' at ' + n.toLocaleString() + ' ' + info.unit + ': ' + parts.join('; ') + '.</li>';
      }
      h += outcomes(scene, sizes, other, FW[other].name, info.unit);
    }
    h += outcomes(scene, sizes, REF, REF_NAME, info.unit);
    h += '</ul></div>';
  }
  return h + '</div>';
}

/** The sizes at which fw failed, and those it didn't run because the memory wasn't free. */
function outcomes(scene, sizes, fw, name, unit) {
  const at = (status) => sizes.filter((s) => (groups[scene][s][fw] ?? []).some(status));
  const list = (xs) => xs.map((s) => s.toLocaleString()).join(', ') + ' ' + unit;
  const failed = at((r) => r.status !== 'ok' && r.status !== 'skipped');
  const skipped = at((r) => r.status === 'skipped');
  let h = '';
  if (failed.length) h += '<li>' + name + ' failed at ' + list(failed) + '.</li>';
  if (skipped.length) h += '<li>' + name + ' not run at ' + list(skipped) + ': more memory than was free.</li>';
  return h;
}

function failures() {
  const failed = results.filter((r) => r.status !== 'ok');
  if (!failed.length) return '<p>Every run finished.</p>';
  let h = '<table><tr><th>Scene</th><th>Framework</th><th>Size</th><th>Run</th><th>Result</th><th style="text-align:left">Detail</th></tr>';
  for (const r of failed) h += '<tr><td>' + r.scene + '</td><td style="text-align:left">' + (FW[r.fw]?.name ?? r.fw) + '</td><td>' + r.rows.toLocaleString() + '</td><td>#' + (r.repeat + 1) + '</td><td>' + r.status + '</td><td style="text-align:left;white-space:normal">' + esc(r.error ?? '') + '</td></tr>';
  return h + '</table>';
}

const env = DATA.environment;
let html = '<h1>CPUI (native) vs shadcn-svelte vs ECharts (Svelte)</h1>';
html += '<p class="env">' + esc([env.date?.slice(0, 16).replace('T', ' '), env.chrome, env.refreshMs ? (1000 / env.refreshMs).toFixed(0) + ' Hz display' : null, env.cpu + ' (' + env.cores + ' threads)', env.memoryGb + ' GB', env.os, env.viewport, env.vsync ? 'vsync on' : 'vsync off (uncapped)', env.headless ? 'headless' : 'windowed', env.repeats + ' repeat' + (env.repeats > 1 ? 's' : '') + ', medians shown'].filter(Boolean).join(' · ')) + '</p>';
html += '<div class="legend">' + Object.keys(FW).filter((fw) => results.some((r) => r.fw === fw)).map((fw) => '<span>' + swatchSvg(fw) + FW[fw].name + '</span>').join('') + '</div>';
html += '<h2>Headlines</h2><p>At the largest size both finished. “Better” means lower for times, memory and CPU, higher for updates per second.</p>' + headlines();

for (const [scene, info] of Object.entries(SCENES)) {
  const bySize = groups[scene];
  if (!bySize) continue;
  const sizes = Object.keys(bySize).map(Number).sort((a, b) => a - b);
  const fws = Object.keys(FW).filter((fw) => sizes.some((n) => bySize[n][fw]));
  const metrics = METRICS.filter((m) => !m.scenes || m.scenes.includes(scene));
  html += '<h2>' + info.title + '</h2><p>' + esc(info.what) + '</p>';
  html += '<div class="grid">';
  for (const id of CHARTED[scene]) {
    const m = METRICS.find((x) => x.id === id);
    html += '<div class="card"><h3>' + esc(m.label) + ' (' + m.unit + ')</h3><p class="sub">' + esc(m.about) + ' ' + (m.better === 'lower' ? 'Lower is better.' : 'Higher is better.') + '</p>' + chart(scene, m, sizes, fws) + '</div>';
  }
  html += '</div><details><summary>All ' + info.title.toLowerCase() + ' numbers (' + metrics.length + ' metrics; median, range across repeats in parentheses)</summary>' + sceneTable(scene, sizes, fws, metrics) + '</details>';
}

html += '<h2>Failures and limits found</h2><p>Runs that crashed, timed out or threw. A failure at a size is a limit of that framework in this setup.</p>' + failures();
html += '<h2>Limitations to keep in mind</h2><ul>' +
  '<li><b>A desktop app against web pages.</b> CPUI runs as the native app it is built to be: drawing with its own threads and presenting straight to its window. shadcn-svelte and ECharts run in Chrome, the way they ship. Whole-app CPU and memory count every Chrome process, because a web app needs them; “Memory the page adds to Chrome” shows the cost of one more tab instead.</li>' +
  '<li><b>Input takes two paths.</b> The native app gets real mouse and keyboard input from Windows (SendInput); the pages get input through the DevTools protocol, which enters Chrome’s input pipeline. Native latency starts before the input is sent; the browser’s starts at the event’s timestamp, a little later, so native latency is measured the stricter way.</li>' +
  '<li><b>Frames end at different points.</b> A native frame ends when its pixels are handed to the window; a browser frame when the main thread has finished it, before the GPU process draws it. Windows composites both afterwards, which is not measured.</li>' +
  '<li><b>CPUI draws a little after you stop scrolling:</b> its scrollbar fades out over a few frames. That work is counted in its CPU.</li>' +
  '<li><b>What only the DOM gives:</b> text selection, find-in-page, browser translation, extensions and links. Native CPUI has its own accessibility tree (AccessKit) and IME.</li>' +
  '<li><b>ECharts is a chart library only;</b> it is compared on the chart scene. shadcn-svelte has no virtual list or table engine of its own; it uses TanStack, as its docs recommend. LayerChart draws SVG: one element per path.</li>' +
  '<li>One machine, at 100% display scale. Run it on the machines your users have.</li>' +
  '</ul>';
html += '<h2>How it was measured</h2><ul>' +
  '<li>Every run starts a fresh process: the native app, or a fresh Chrome profile loading one page from a local server. Frameworks alternate order between repeats.</li>' +
  '<li>Identical data: one seeded generator implemented in Rust and JavaScript produces the same rows and points. Identical font: both Inter files, embedded in CPUI and loaded with @font-face elsewhere. Identical layout: same widths, row height 32 px, the same 1280×800 client area.</li>' +
  '<li>Identical input: 120 px wheel steps (3 notches in CPUI, at 40 px per line), 3000 px jumps, the same keys, at the same rate for every app. Smooth scrolling and background throttling are off in Chrome.</li>' +
  '<li>CPU time: the native process from Windows; Chrome’s own figure for each of its processes. Memory: private bytes and working set from the operating system, sampled every 200 ms. Frames: CPUI reports each frame it draws (CPUI_FRAMES); the pages time requestAnimationFrame. Latency: from the input event to the end of the frame that shows it.</li>' +
  '<li>Equivalent work: virtualized lists build one screen of rows beyond the visible ones on each side in both frameworks; filters recompute only when the text changes; streaming updates wait for the previous update to be rendered in all three.</li>' +
  '<li>Production builds: Rust release with LTO for the native app; Vite production builds of Svelte 5 with shadcn-svelte, LayerChart and ECharts (imported piece by piece).</li>' +
  '</ul><p>Raw data: <code>results/latest.json</code> · Every run and phase has more numbers (script, layout, long tasks, CPUI frame times) than the report shows.</p>';
document.getElementById('app').innerHTML = html;

// Hover: a crosshair and a tooltip with every framework's value at that size.
const tip = document.getElementById('tip');
document.addEventListener('pointermove', (e) => {
  const hit = e.target.closest?.('.hit');
  document.querySelectorAll('.cross').forEach((c) => c.setAttribute('visibility', 'hidden'));
  if (!hit) { tip.hidden = true; return; }
  const t = tips[hit.dataset.tip];
  const cross = hit.ownerSVGElement.querySelector('.cross');
  cross.setAttribute('x1', hit.dataset.x); cross.setAttribute('x2', hit.dataset.x); cross.setAttribute('visibility', 'visible');
  tip.innerHTML = '<b>' + esc(t.title) + '</b>' + t.rows.map(({ fw, p }) => '<div><span>' + swatchSvg(fw) + FW[fw].name + '</span><span>' + (p.value != null ? fmt(p.value, t.metric.unit) : p.failed.length ? p.failed[0].status : '–') + '</span></div>').join('');
  tip.hidden = false;
  const x = Math.min(e.clientX + 14, innerWidth - tip.offsetWidth - 8);
  tip.style.left = x + 'px';
  tip.style.top = (e.clientY + 14) + 'px';
});
`;

// Last, so that CSS and CLIENT above are defined.
const isMain = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  const bench = resolve(dirname(fileURLToPath(import.meta.url)), '..');
  const input = process.argv[2] ? resolve(process.argv[2]) : join(bench, 'results', 'latest.json');
  const out = join(dirname(input), 'report.html');
  writeReport(JSON.parse(readFileSync(input, 'utf8')), out);
  console.log(`Report: ${out}`);
}
