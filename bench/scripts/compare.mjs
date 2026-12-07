// npm run compare: CPUI as a desktop app next to shadcn-svelte and ECharts (Svelte), each in its
// own window and its own processes, with the same live numbers for all of them.
//
//   npm run compare
//   npm run compare -- --scene table --rows 100000
//
// Each browser framework gets its own Chrome, as in `npm run bench`, so that its processes are
// its alone. Every app is measured the same way, from outside: Windows reports the CPU time,
// private memory and working set of all its processes. Nothing runs in the pages to measure
// them (the harness's ?watch frame loop would itself cost CPU).
//
// The control page (dist/live.html) opens scenes and drives every app; its own Chrome is not
// counted. Close it to quit everything. This is for watching; the measurements are `npm run bench`.

import { spawnSync } from 'node:child_process';
import { createReadStream, existsSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, extname, join, normalize, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer';
import { NativeApp, OsInput, buildNative, waitForWindow } from './native.mjs';
import { parseSize, tooBig } from './sizes.mjs';

const bench = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const arg = (name, fallback) => (args.includes(name) ? args[args.indexOf(name) + 1] : fallback);

if (process.platform !== 'win32') {
  console.error('npm run compare drives the native window with Windows input; on other systems use dist/compare.html.');
  process.exit(1);
}
if (!existsSync(join(bench, 'dist', 'live.html'))) {
  console.error('Build first: npm run build');
  process.exit(1);
}
if (!args.includes('--no-build')) buildNative();

const FW = {
  'cpui-native': { name: 'CPUI (native)', native: true },
  'shadcn-svelte': { name: 'shadcn-svelte', page: 'svelte' },
  'echarts-svelte': { name: 'ECharts (Svelte)', page: 'echarts-svelte' },
};
const SCENES = {
  components: ['cpui-native', 'shadcn-svelte'],
  list: ['cpui-native', 'shadcn-svelte'],
  table: ['cpui-native', 'shadcn-svelte'],
  cards: ['cpui-native', 'shadcn-svelte'],
  chart: ['cpui-native', 'echarts-svelte', 'shadcn-svelte'],
};

// As in the benchmark: wheel events scroll at once, and nothing slows down when covered.
const FLAGS = [
  '--no-first-run',
  '--no-default-browser-check',
  '--disable-extensions',
  '--disable-sync',
  '--disable-default-apps',
  '--disable-background-networking',
  '--disable-component-update',
  '--disable-renderer-backgrounding',
  '--disable-backgrounding-occluded-windows',
  '--disable-background-timer-throttling',
  '--disable-smooth-scrolling',
  '--disable-features=SpareRendererForSitePerProcess,Translate,MediaRouter,OptimizationHints',
];

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// --- Where the windows go. ---

function screen() {
  const r = spawnSync('powershell.exe', ['-NoProfile', '-Command',
    'Add-Type -AssemblyName System.Windows.Forms; $a = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea; "$($a.X) $($a.Y) $($a.Width) $($a.Height)"; ' +
    '(Get-CimInstance Win32_VideoController | Where-Object CurrentRefreshRate | Select-Object -First 1).CurrentRefreshRate'], { encoding: 'utf8' });
  const [area, hz] = r.stdout.trim().split(/\r?\n/);
  const [x, y, w, h] = area.split(' ').map(Number);
  return { x, y, w, h, refreshMs: Number(hz) > 1 ? 1000 / Number(hz) : 1000 / 60 };
}
const area = screen();

/**
 * The apps in a row, each showing the 1280×800 layout at the same scale (at most 100%), and the
 * control page to their right or below them, whichever leaves the apps larger.
 */
function layout(n) {
  const border = { w: 16, h: 40 };
  const side = 560;
  const strip = 440;
  const right = Math.min(1, (area.w - side - n * border.w) / (n * 1280), (area.h - border.h) / 800);
  const below = Math.min(1, (area.w - n * border.w) / (n * 1280), (area.h - strip - border.h) / 800);
  // CPUI's zoom goes down to 50%.
  const zoom = Math.max(0.5, Math.floor(Math.max(right, below) * 100) / 100);
  const w = Math.round(1280 * zoom) + border.w;
  const h = Math.round(800 * zoom) + border.h;
  const apps = Array.from({ length: n }, (_, i) => ({ x: area.x + i * w, y: area.y, w, h }));
  const control =
    right >= below
      ? { x: area.x + n * w, y: area.y, w: area.w - n * w, h: area.h }
      : { x: area.x, y: area.y + h, w: area.w, h: area.h - h };
  return { zoom, apps, control };
}

// --- Measuring a set of processes, the same way for every app. ---

const stats = new OsInput();
const driver = new OsInput();
await Promise.all([stats.ready, driver.ready]);

/** CPU time, private bytes and working set of each process, from Windows. */
async function usage(pids) {
  const out = await Promise.all(pids.map(async (pid) => [pid, await stats.cpu(pid), await stats.mem(pid)]));
  return out.filter(([, cpu, mem]) => cpu != null && mem != null);
}

class Meter {
  #last = new Map();
  #t = 0;

  /** The share of one core used since the last call, and memory now, over `pids`. */
  async read(pids) {
    const now = Date.now();
    const list = await usage(pids);
    let cpu = 0;
    for (const [pid, ms] of list) {
      // A process that started since the last reading counts from its start.
      cpu += ms - (this.#last.get(pid) ?? (this.#t ? 0 : ms));
    }
    const pct = this.#t ? (cpu / (now - this.#t)) * 100 : null;
    this.#last = new Map(list.map(([pid, ms]) => [pid, ms]));
    this.#t = now;
    return {
      cpuPct: pct,
      memMb: list.reduce((a, [, , m]) => a + m.priv, 0) / 1048576,
      wsMb: list.reduce((a, [, , m]) => a + m.ws, 0) / 1048576,
      procs: list.length,
    };
  }
}

// --- The apps. ---

class Native {
  constructor(id, scene, rows, rect, zoom) {
    this.id = id;
    this.app = new NativeApp({ scene, rows, x: rect.x, y: rect.y, zoom });
    this.meter = new Meter();
    this.readyMs = null;
  }

  async ready() {
    const r = await this.app.ready(120_000);
    this.readyMs = r.readyMs;
    this.window = await waitForWindow(stats, this.app.pid, 10_000);
  }

  async sample() {
    const now = Date.now();
    const a = this.app;
    if (a.frames.length > 20_000) a.frames.splice(0, a.frames.length - 5_000);
    const recent = a.frames.filter((f) => f.drawn && f.end >= now - 1000).map((f) => f.dur).sort((x, y) => x - y);
    return {
      ...(await this.meter.read([a.pid])),
      readyMs: this.readyMs,
      updates: recent.length,
      frameMs: recent.length ? recent[recent.length >> 1] : null,
      worstMs: recent.length ? recent[recent.length - 1] : null,
      exited: a.exited,
    };
  }

  async command(cmd, ms) {
    if (cmd === 'sort') return this.app.act('sort', 120_000);
    if (cmd === 'scroll') {
      // Real wheel input at the window's centre, a notch (40 px) per display refresh, like the
      // pages' 40 px per frame. It holds the mouse pointer meanwhile.
      const r = (await stats.rect(this.app.pid)) ?? this.window;
      const count = Math.round(ms / area.refreshMs);
      await driver.wheelRun(r.x + r.w / 2, r.y + r.h / 2, count, -120, area.refreshMs);
      return null;
    }
    this.app.send(cmd);
    return null;
  }

  async close() {
    this.app.quit();
  }
}

class Browser {
  constructor(id, scene, rows, rect, zoom, origin) {
    this.id = id;
    this.url = `${origin}/dist/${FW[id].page}.html?scene=${scene}&rows=${rows}`;
    this.rect = rect;
    this.zoom = zoom;
    this.meter = new Meter();
    this.readyMs = null;
    this.task = null;
  }

  async ready() {
    const { rect, zoom } = this;
    this.browser = await puppeteer.launch({
      headless: false,
      defaultViewport: { width: 1280, height: 800, deviceScaleFactor: zoom },
      args: [...FLAGS, '--app=about:blank', `--window-position=${rect.x},${rect.y}`, `--window-size=${rect.w},${rect.h}`],
    });
    this.page = (await this.browser.pages())[0] ?? (await this.browser.newPage());
    this.cdp = await this.page.createCDPSession();
    this.bcdp = await this.browser.target().createCDPSession();
    await this.cdp.send('Performance.enable');
    // A page out of memory crashes; don't wait for the timeout then.
    const crashed = new Promise((_, fail) => this.page.once('error', () => fail(new Error('the page crashed (out of memory)'))));
    crashed.catch(() => {});
    await Promise.race([crashed, this.page.goto(this.url, { waitUntil: 'domcontentloaded', timeout: 120_000 })]);
    await Promise.race([crashed, this.page.waitForFunction(() => window.__bench?.isReady || window.__bench?.errors.length, { timeout: 120_000, polling: 50 })]);
    const errors = await this.page.evaluate(() => __bench.errors);
    if (errors.length) throw new Error(errors[0]);
    this.readyMs = await this.page.evaluate(() => __bench.marks.readyMs);
  }

  async sample() {
    const { processInfo } = await this.bcdp.send('SystemInfo.getProcessInfo');
    const { metrics } = await this.cdp.send('Performance.getMetrics');
    const task = metrics.find((m) => m.name === 'TaskDuration').value * 1000;
    const updates = await this.page.evaluate(() => __bench.appFrames);
    const now = Date.now();
    const last = this.last;
    this.last = { now, task, updates };
    return {
      ...(await this.meter.read(processInfo.map((p) => p.id))),
      readyMs: this.readyMs,
      updates: last ? ((updates - last.updates) / (now - last.now)) * 1000 : null,
      mainPct: last ? ((task - last.task) / (now - last.now)) * 100 : null,
    };
  }

  async command(cmd, ms) {
    if (cmd === 'sort') return this.page.evaluate(() => __bench.act('sort'));
    if (cmd === 'scroll') {
      await this.page.evaluate(() => __bench.control('scroll:on'));
      await sleep(ms);
      await this.page.evaluate(() => __bench.control('scroll:off'));
      return null;
    }
    await this.page.evaluate((c) => __bench.control(c), cmd);
    return null;
  }

  async close() {
    await this.browser?.close().catch(() => {});
  }
}

// --- The session: one scene and size at a time. ---

let session = { scene: null, rows: null, zoom: 1, apps: [], status: 'starting' };
let opening = Promise.resolve();
const latest = new Map();

async function open(scene, rows) {
  const ids = SCENES[scene];
  if (!ids) throw new Error(`unknown scene ${scene}`);
  for (const app of session.apps) await app.close();
  latest.clear();
  const { zoom, apps: rects, control } = layout(ids.length);
  session = { scene, rows, zoom, apps: [], status: 'starting' };
  await moveControl(control);
  // One at a time, so that each starts on a quiet machine.
  for (const [i, id] of ids.entries()) {
    session.status = `starting ${FW[id].name}…`;
    // Started anyway, an app too big for the memory would page to disk and stall the machine.
    const why = tooBig(id, scene, rows);
    if (why) {
      session.apps.push({ id, error: `not started: ${why}`, close() {} });
      continue;
    }
    const app = FW[id].native ? new Native(id, scene, rows, rects[i], zoom) : new Browser(id, scene, rows, rects[i], zoom, origin);
    session.apps.push(app);
    try {
      await app.ready();
    } catch (e) {
      app.error = String(e.message || e).split('\n')[0];
      // Its window would only be blank, and it may hold gigabytes.
      await app.close();
    }
  }
  session.status = 'ready';
}

function apps(target) {
  return session.apps.filter((a) => !a.error && (!target || a.id === target));
}

async function command(body) {
  if (body.cmd === 'open') {
    opening = opening.then(() => open(body.scene, body.rows)).catch((e) => (session.status = String(e.message || e)));
    return { ok: true };
  }
  await opening;
  const ms = body.ms ?? 5000;
  const results = {};
  await Promise.all(
    apps(body.app).map(async (app) => {
      try {
        results[app.id] = await app.command(body.cmd, ms);
      } catch (e) {
        results[app.id] = { error: String(e.message || e).split('\n')[0] };
      }
    }),
  );
  return { results };
}

// Every 500 ms: each app's numbers, to every open control page.
const clients = new Set();
let sampling = false;
setInterval(async () => {
  if (sampling) return;
  sampling = true;
  try {
    for (const app of session.apps) {
      if (app.error || app.readyMs == null) continue;
      try {
        latest.set(app.id, await app.sample());
      } catch {
        // Closing or not ready yet.
      }
    }
    const payload = JSON.stringify({
      scene: session.scene,
      rows: session.rows,
      zoom: session.zoom,
      status: session.status,
      refreshHz: Math.round(1000 / area.refreshMs),
      apps: session.apps.map((a) => ({ id: a.id, name: FW[a.id].name, error: a.error ?? null, ...(latest.get(a.id) ?? {}) })),
    });
    for (const res of clients) res.write(`data: ${payload}\n\n`);
  } finally {
    sampling = false;
  }
}, 500);

// --- The page server and the control page. ---

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.wasm': 'application/wasm',
  '.ttf': 'font/ttf',
  '.json': 'application/json',
};

const server = createServer((req, res) => {
  const url = new URL(req.url, 'http://x');
  if (url.pathname === '/api/stats') {
    res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store', connection: 'keep-alive' });
    clients.add(res);
    req.on('close', () => clients.delete(res));
    return;
  }
  if (url.pathname === '/api/command' && req.method === 'POST') {
    let body = '';
    req.on('data', (d) => (body += d));
    req.on('end', async () => {
      try {
        const out = await command(JSON.parse(body));
        res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(out));
      } catch (e) {
        res.writeHead(500, { 'content-type': 'application/json' }).end(JSON.stringify({ error: String(e.message || e) }));
      }
    });
    return;
  }
  const path = normalize(decodeURIComponent(url.pathname)).replace(/^([/\\])+/, '');
  let file = join(bench, path);
  if (!file.startsWith(bench)) return res.writeHead(403).end();
  if (existsSync(file) && statSync(file).isDirectory()) file = join(file, 'index.html');
  if (!existsSync(file)) return res.writeHead(404).end();
  res.writeHead(200, { 'content-type': TYPES[extname(file)] || 'application/octet-stream', 'cache-control': 'no-store' });
  createReadStream(file).pipe(res);
});
await new Promise((done) => server.listen(0, '127.0.0.1', done));
const origin = `http://127.0.0.1:${server.address().port}`;

const first = SCENES[arg('--scene', 'components')] ? arg('--scene', 'components') : 'components';
const firstRows = args.includes('--rows') ? parseSize(arg('--rows')) : null;
const start = layout(SCENES[first].length).control;
const controlBrowser = await puppeteer.launch({
  headless: false,
  defaultViewport: null,
  args: ['--no-first-run', '--no-default-browser-check', '--disable-extensions', `--window-position=${start.x},${start.y}`, `--window-size=${start.w},${start.h}`, '--app=about:blank'],
});
const controlPage = (await controlBrowser.pages())[0] ?? (await controlBrowser.newPage());

/** Moves the control page's window. */
async function moveControl(rect) {
  try {
    const cdp = await controlPage.createCDPSession();
    const { windowId } = await cdp.send('Browser.getWindowForTarget');
    await cdp.send('Browser.setWindowBounds', { windowId, bounds: { left: rect.x, top: rect.y, width: rect.w, height: rect.h, windowState: 'normal' } });
    await cdp.detach();
  } catch {
    // Not important.
  }
}

const query = new URLSearchParams({ scene: first, ...(firstRows ? { rows: String(firstRows) } : {}) });
await controlPage.goto(`${origin}/dist/live.html?${query}`);
console.log(`Live comparison: ${origin}/dist/live.html. Close the control window to quit.`);

const quit = async () => {
  for (const app of session.apps) await app.close();
  stats.close();
  driver.close();
  server.close();
  setTimeout(() => process.exit(0), 1200);
};
controlBrowser.on('disconnected', quit);
process.on('SIGINT', () => controlBrowser.close().catch(quit));
