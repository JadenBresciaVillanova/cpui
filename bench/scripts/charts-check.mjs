// Opens every example in headless Chrome and records which render, their time to first frame, the
// data they use, and a screenshot: charts/results/<library>/.
//
//   node scripts/charts-check.mjs                  every ECharts example
//   node scripts/charts-check.mjs --lib layerchart every LayerChart example
//   node scripts/charts-check.mjs LineChart/basic BarChart   by name or component
//   node scripts/charts-check.mjs --no-shots       statuses only
//
// Pages run in UTC with a fixed clock and seeded randomness (charts/src/determinism.js), so the
// data and screenshots are the same on every run.

import { createReadStream, existsSync, mkdirSync, statSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, extname, join, normalize, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer';

const bench = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const dist = join(bench, 'charts', 'dist');
const args = process.argv.slice(2);
const lib = args.includes('--lib') ? args[args.indexOf('--lib') + 1] : 'echarts';
const PAGE = { echarts: 'ec.html', layerchart: 'lc.html' }[lib];
if (!PAGE) throw new Error(`unknown library ${lib}`);
const out = join(bench, 'charts', 'results', lib);
const vendorEcharts = join(bench, 'charts', 'vendor', 'echarts');
const shots = !args.includes('--no-shots');
const filters = args.filter((a, i) => !a.startsWith('--') && args[i - 1] !== '--lib');
const WIDTH = 800;
const TIMEOUT = 30_000;
const PARALLEL = 6;

if (!existsSync(join(dist, PAGE))) {
  console.error('Build first: npx vite build --config charts/vite.config.js');
  process.exit(1);
}

const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.ttf': 'font/ttf', '.csv': 'text/csv', '.svg': 'image/svg+xml', '.png': 'image/png' };
const server = createServer((req, res) => {
  const path = normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname)).replace(/^([/\\])+/, '');
  // The ECharts gallery's data files, its ROOT_PATH.
  const base = path.startsWith('echarts-root') ? vendorEcharts : dist;
  let file = join(base, path.replace(/^echarts-root[\/]?/, ''));
  if (!file.startsWith(base)) return res.writeHead(403).end();
  if (existsSync(file) && statSync(file).isDirectory()) file = join(file, 'index.html');
  if (!existsSync(file)) return res.writeHead(404).end();
  res.writeHead(200, { 'content-type': TYPES[extname(file)] || 'application/octet-stream' });
  createReadStream(file).pipe(res);
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const origin = `http://127.0.0.1:${server.address().port}`;

const browser = await puppeteer.launch({ headless: true, args: ['--force-color-profile=srgb', '--font-render-hinting=none'] });
const index = await browser.newPage();
await index.goto(`${origin}/${PAGE}`);
let names = await index.$$eval('a[href^="?example="]', (as) => as.map((a) => a.getAttribute('href').slice('?example='.length)));
await index.close();
if (filters.length) names = names.filter((n) => filters.some((f) => n === f || n.startsWith(`${f}/`)));
console.log(`${names.length} examples`);

mkdirSync(join(out, 'shots'), { recursive: true });
mkdirSync(join(out, 'data'), { recursive: true });
const results = {};
let done = 0;

async function check(name) {
  const page = await browser.newPage();
  await page.emulateTimezone('UTC');
  await page.setViewport({ width: WIDTH, height: 600, deviceScaleFactor: 1 });
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  const r = { status: 'ok' };
  try {
    await page.goto(`${origin}/${PAGE}?example=${name}&width=${WIDTH}`, { waitUntil: 'load', timeout: TIMEOUT });
    await page.waitForFunction(() => window.__chart.ready || window.__chart.error, { timeout: TIMEOUT, polling: 50 });
    const state = await page.evaluate(() => window.__chart);
    if (state.error) {
      r.status = 'error';
      r.error = state.error.split('\n')[0];
    } else {
      r.readyMs = Math.round(state.readyMs);
      if (state.exports) r.exports = state.exports;
      if (state.note) r.note = state.note;
      if (state.sets) r.sets = state.sets;
      const data = state.option ?? state.data;
      if (data != null) writeFileSync(join(out, 'data', `${name.replace('/', '__')}.json`), JSON.stringify(data));
      const frame = await page.$('.frame');
      if (shots && frame) await frame.screenshot({ path: join(out, 'shots', `${name.replace('/', '__')}.png`) });
    }
  } catch (e) {
    r.status = /timeout/i.test(e.message) ? 'timeout' : 'error';
    r.error = (errors[0] ?? e.message).split('\n')[0];
  }
  if (errors.length && r.status === 'ok') r.warnings = errors.slice(0, 3);
  await page.close();
  results[name] = r;
  done++;
  if (r.status !== 'ok' || done % 50 === 0) console.log(`[${done}/${names.length}] ${name}: ${r.status}${r.error ? ` (${r.error.slice(0, 120)})` : ''}`);
}

const queue = [...names];
await Promise.all(Array.from({ length: PARALLEL }, async () => {
  while (queue.length) await check(queue.shift());
}));
await browser.close();
server.close();

const summary = {};
for (const r of Object.values(results)) summary[r.status] = (summary[r.status] ?? 0) + 1;
const file = join(out, 'status.json');
const all = existsSync(file) ? JSON.parse((await import('node:fs')).readFileSync(file, 'utf8')) : {};
writeFileSync(file, JSON.stringify({ ...all, ...results }, null, 1));
console.log(JSON.stringify(summary));
