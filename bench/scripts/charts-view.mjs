// Writes charts/results/echarts/index.html: every ECharts gallery example with the browser's
// screenshot, CPUI's render and their diff side by side, their mismatch and paint times, and
// opens it.
//
//   npm run charts:view              after npm run charts:check and npm run charts:cpui
//   npm run charts:view -- --no-open

import { spawn } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const bench = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const dir = join(bench, 'charts', 'results', 'echarts');
const timingsPath = join(dir, 'cpui', 'timings.json');
if (!existsSync(timingsPath)) {
  console.error('No CPUI results yet: run npm run charts:check, then npm run charts:cpui.');
  process.exit(1);
}
const timings = JSON.parse(readFileSync(timingsPath, 'utf8'));
const status = existsSync(join(dir, 'status.json')) ? JSON.parse(readFileSync(join(dir, 'status.json'), 'utf8')) : {};
const rows = Object.entries(timings).map(([name, t]) => ({
  name,
  mismatch: t.mismatch == null ? null : t.mismatch * 100,
  paintMs: t.paintMs,
  parseMs: t.parseMs,
  readyMs: status[name]?.readyMs ?? null,
}));

const count = (limit) => rows.filter((r) => r.mismatch != null && r.mismatch < limit).length;
const mean = rows.reduce((s, r) => s + (r.mismatch ?? 0), 0) / Math.max(rows.length, 1);
const summary = [1, 2, 5, 10, 20].map((l) => `<b>${count(l)}</b> under ${l}%`).join(' · ');

const html = `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>ECharts vs CPUI</title>
<style>
  body { font: 13px system-ui, sans-serif; margin: 0; color: #222; background: #f4f5f7; }
  header { position: sticky; top: 0; z-index: 1; background: #fff; border-bottom: 1px solid #ddd; padding: 10px 16px; display: flex; gap: 16px; align-items: center; flex-wrap: wrap; }
  header h1 { font-size: 16px; margin: 0; }
  input, select { font: inherit; padding: 4px 6px; }
  .row { background: #fff; margin: 12px 16px; border: 1px solid #ddd; border-radius: 6px; padding: 10px; }
  .row h2 { font-size: 14px; margin: 0 0 8px; display: flex; gap: 12px; align-items: baseline; }
  .tag { font-weight: normal; color: #555; }
  .bad { color: #c62828; } .ok { color: #9a6b00; } .good { color: #2e7d32; }
  .imgs { display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; }
  .imgs figure { margin: 0; }
  .imgs figcaption { color: #666; margin-bottom: 4px; }
  .imgs img { width: 100%; border: 1px solid #eee; background: #fff; display: block; }
  .flip img.cpui { display: none; }
</style>
<header>
  <h1>ECharts gallery vs CPUI</h1>
  <span>${rows.length} examples · ${summary} · mean ${mean.toFixed(1)}% of pixels differ</span>
  <input id="q" placeholder="Filter by name" autofocus>
  <select id="sort">
    <option value="worst">Worst match first</option>
    <option value="best">Best match first</option>
    <option value="name">By name</option>
    <option value="slow">Slowest CPUI paint first</option>
  </select>
</header>
<main id="list"></main>
<script>
const rows = ${JSON.stringify(rows)};
const cls = (m) => m == null ? '' : m < 2 ? 'good' : m < 10 ? 'ok' : 'bad';
const fmt = (v, d = 2) => v == null ? '–' : v.toFixed(d);
function render() {
  const q = document.getElementById('q').value.toLowerCase();
  const sort = document.getElementById('sort').value;
  const list = rows.filter((r) => r.name.toLowerCase().includes(q));
  const by = {
    worst: (a, b) => (b.mismatch ?? 101) - (a.mismatch ?? 101),
    best: (a, b) => (a.mismatch ?? 101) - (b.mismatch ?? 101),
    name: (a, b) => a.name.localeCompare(b.name),
    slow: (a, b) => b.paintMs - a.paintMs,
  }[sort];
  list.sort(by);
  document.getElementById('list').innerHTML = list.map((r) => \`
    <section class="row">
      <h2>\${r.name}
        <span class="tag \${cls(r.mismatch)}">\${fmt(r.mismatch)}% of pixels differ</span>
        <span class="tag">CPUI paint \${fmt(r.paintMs, 3)} ms</span>
        <span class="tag">ECharts page ready \${r.readyMs ?? '–'} ms</span>
      </h2>
      <div class="imgs">
        <figure><figcaption>ECharts (browser)</figcaption><img loading="lazy" src="shots/\${r.name}.png"></figure>
        <figure><figcaption>CPUI (Rust)</figcaption><img loading="lazy" src="cpui/\${r.name}.png"></figure>
        <figure><figcaption>Diff: blue = CPUI darker, red = CPUI lighter</figcaption><img loading="lazy" src="cpui/\${r.name}.diff.png"></figure>
      </div>
    </section>\`).join('');
}
document.getElementById('q').addEventListener('input', render);
document.getElementById('sort').addEventListener('change', render);
render();
</script>
`;

const out = join(dir, 'index.html');
writeFileSync(out, html);
console.log(`Wrote ${out}`);
if (!process.argv.includes('--no-open')) {
  const opener = process.platform === 'win32' ? ['cmd', ['/c', 'start', '', out]] : process.platform === 'darwin' ? ['open', [out]] : ['xdg-open', [out]];
  spawn(opener[0], opener[1], { detached: true, stdio: 'ignore' }).unref();
}
