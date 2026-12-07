// The benchmark runner: every framework, scene and size, each in a fresh process, given the same
// input and measured the same way.
//
// By default: CPUI as a native desktop app (real OS input, its own process measured) against
// shadcn-svelte and ECharts in Svelte, each in a fresh Chrome (input through the DevTools protocol).
//
//   npm run bench                      everything, 3 repeats
//   npm run bench:quick                fewer sizes, 1 repeat
//   npm run bench -- --scenes list,chart --rows 1000,1000000 --fw cpui-native,shadcn-svelte --repeats 5
//   npm run bench -- --all             also CPUI in the browser (WASM), shadcn/ui (React), ECharts (plain JS)
//   npm run bench -- --dpr 2           a 2x (Retina/HiDPI) display
//   npm run bench -- --uncapped        no vsync: frames as fast as each framework can draw
//   npm run bench -- --huge            also 5M, 50M, 500M, 1B, 5B and 10B rows and points
//   npm run bench -- --scenes list --rows 5m,50m
//
// A run that needs more memory than is free is skipped, not started: --force starts it anyway.
//   npm run bench -- --headless        no window (less realistic GPU path)
//
// Measures, per run: download size, time to content, data generation, CPU time of the page's
// renderer, GPU and browser processes, main-thread time, memory of those processes (from the
// operating system), JS heap, WASM memory, DOM nodes, frame intervals, dropped frames, input
// latency, long tasks, and updates per second. Writes results/latest.json and results/report.html.

import { spawn, spawnSync } from 'node:child_process';
import { createReadStream, existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import os from 'node:os';
import { dirname, extname, join, normalize, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';
import puppeteer from 'puppeteer';
import { NativeApp, OsInput, buildNative, exe, waitForWindow } from './native.mjs';
import { writeReport } from './report.mjs';
import { HUGE, parseSize, tooBig } from './sizes.mjs';

const bench = resolve(dirname(fileURLToPath(import.meta.url)), '..');

// --- What to run. ---

// The main comparison first; the rest run with --all or when named with --fw.
const MAIN = ['cpui-native', 'shadcn-svelte', 'echarts-svelte'];
const MATRIX = {
  list: { fws: ['cpui-native', 'shadcn-svelte', 'cpui', 'shadcn'], rows: [1_000, 10_000, 100_000, 1_000_000] },
  table: { fws: ['cpui-native', 'shadcn-svelte', 'cpui', 'shadcn'], rows: [1_000, 10_000, 100_000, 1_000_000] },
  cards: { fws: ['cpui-native', 'shadcn-svelte', 'cpui', 'shadcn'], rows: [100, 1_000, 5_000] },
  chart: { fws: ['cpui-native', 'echarts-svelte', 'shadcn-svelte', 'cpui', 'echarts', 'shadcn'], rows: [1_000, 10_000, 100_000, 1_000_000] },
};
// The page of each browser framework in dist/.
const PAGE = { cpui: 'cpui', shadcn: 'shadcn', echarts: 'echarts', 'shadcn-svelte': 'svelte', 'echarts-svelte': 'echarts-svelte', blank: 'blank' };
const QUICK = {
  list: [1_000, 100_000],
  table: [1_000, 100_000],
  cards: [100, 1_000],
  chart: [1_000, 100_000],
};

function parseArgs(argv) {
  const opts = { repeats: 3, dpr: 1, uncapped: false, headless: false, timeout: 120_000, quick: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const value = () => argv[++i];
    if (a === '--scenes') opts.scenes = value().split(',');
    else if (a === '--fw') opts.fws = value().split(',');
    else if (a === '--rows') opts.rows = value().split(',').map(parseSize);
    else if (a === '--repeats') opts.repeats = Number(value());
    else if (a === '--dpr') opts.dpr = Number(value());
    else if (a === '--timeout') opts.timeout = Number(value()) * 1000;
    else if (a === '--uncapped') opts.uncapped = true;
    else if (a === '--headless') opts.headless = true;
    else if (a === '--quick') opts.quick = true;
    else if (a === '--huge') opts.huge = true;
    else if (a === '--force') opts.force = true;
    else if (a === '--all') opts.all = true;
    else if (a === '--help' || a === '-h') {
      console.log(readUsage());
      process.exit(0);
    } else throw new Error(`unknown option ${a}`);
  }
  if (opts.quick && !argv.includes('--repeats')) opts.repeats = 1;
  return opts;
}

function readUsage() {
  return 'npm run bench -- [--scenes list,table,cards,chart] [--fw cpui-native,shadcn-svelte,echarts-svelte] [--rows 1000,100k,5m,1b]\n' +
    '                    [--all] [--repeats 3] [--quick] [--huge] [--force] [--dpr 1] [--uncapped] [--headless] [--timeout seconds]\n' +
    '--huge adds 5M to 10B rows and points. A run that needs more memory than is free is skipped unless --force.\n' +
    'Frameworks: cpui-native, shadcn-svelte, echarts-svelte (the default); also cpui (WASM in Chrome),\n' +
    'shadcn (React) and echarts (plain JS) with --all or when named.';
}

function plan(opts) {
  const runs = [];
  for (let repeat = 0; repeat < opts.repeats; repeat++) {
    if (!opts.fws || opts.fws.some((fw) => fw !== 'cpui-native')) runs.push({ scene: 'blank', fw: 'blank', rows: 0, repeat });
    for (const [scene, { fws, rows }] of Object.entries(MATRIX)) {
      if (opts.scenes && !opts.scenes.includes(scene)) continue;
      let sizes = opts.rows ?? (opts.quick ? QUICK[scene] : rows);
      if (opts.huge && !opts.rows && scene !== 'cards') sizes = [...sizes, ...HUGE];
      const chosen = fws.filter((fw) => (opts.fws ? opts.fws.includes(fw) : opts.all || MAIN.includes(fw)));
      if (!chosen.length) continue;
      for (const n of sizes) {
        // Alternate which framework goes first, so that none always runs on a cold or warm machine.
        const k = repeat % chosen.length;
        for (const fw of [...chosen.slice(k), ...chosen.slice(0, k)]) runs.push({ scene, fw, rows: n, repeat });
      }
    }
  }
  return runs;
}

// --- A static server for dist/ (pages) and results/. ---

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.wasm': 'application/wasm',
  '.ttf': 'font/ttf',
  '.json': 'application/json',
};

function serve(root) {
  const server = createServer((req, res) => {
    const path = normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname)).replace(/^([/\\])+/, '');
    let file = join(root, path);
    if (!file.startsWith(root)) return res.writeHead(403).end();
    if (existsSync(file) && statSync(file).isDirectory()) file = join(file, 'index.html');
    if (!existsSync(file)) return res.writeHead(404).end();
    res.writeHead(200, { 'content-type': TYPES[extname(file)] || 'application/octet-stream', 'cache-control': 'no-store' });
    createReadStream(file).pipe(res);
  });
  return new Promise((done) => server.listen(0, '127.0.0.1', () => done(server)));
}

// --- Memory: sampled from the operating system, for the browser's processes. ---

class Memory {
  samples = [];
  #child = null;
  #timer = null;

  start(pids) {
    this.stop();
    if (!pids.length) return;
    if (process.platform === 'win32') {
      // One PowerShell for the whole run: private bytes and working set every 200 ms.
      const script =
        `$ids = @(${pids.join(',')}); while ($true) { $t = [DateTimeOffset]::Now.ToUnixTimeMilliseconds(); ` +
        `foreach ($p in (Get-Process -Id $ids -ErrorAction SilentlyContinue)) { "$t;$($p.Id);$($p.PrivateMemorySize64);$($p.WorkingSet64)" }; ` +
        `[Console]::Out.Flush(); Start-Sleep -Milliseconds 200 }`;
      this.#child = spawn('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', script], { stdio: ['ignore', 'pipe', 'ignore'] });
      let rest = '';
      this.#child.stdout.on('data', (chunk) => {
        const lines = (rest + chunk).split(/\r?\n/);
        rest = lines.pop();
        for (const line of lines) {
          const [t, pid, priv, ws] = line.split(';').map(Number);
          if (pid) this.samples.push({ t, pid, priv, ws });
        }
      });
    } else {
      // ps reports the resident set only; it stands in for both.
      const sample = () => {
        const ps = spawn('ps', ['-o', 'pid=,rss=', '-p', pids.join(',')]);
        let out = '';
        ps.stdout.on('data', (d) => (out += d));
        ps.on('close', () => {
          const t = Date.now();
          for (const line of out.trim().split('\n')) {
            const [pid, rss] = line.trim().split(/\s+/).map(Number);
            if (pid) this.samples.push({ t, pid, priv: rss * 1024, ws: rss * 1024 });
          }
        });
      };
      sample();
      this.#timer = setInterval(sample, 200);
    }
  }

  stop() {
    this.#child?.kill();
    this.#child = null;
    clearInterval(this.#timer);
  }

  /** Peak and last of the summed renderer, GPU and both, between t0 and t1 (wall clock). */
  between(t0, t1, types) {
    const byTime = new Map();
    for (const s of this.samples) {
      if (s.t < t0 || s.t > t1 + 250) continue;
      const kind = types.get(s.pid);
      if (!kind) continue;
      const at = byTime.get(s.t) ?? { renderer: 0, gpu: 0, rendererWs: 0, gpuWs: 0, all: 0, allWs: 0 };
      at.all += s.priv;
      at.allWs += s.ws;
      if (kind === 'renderer' || kind === 'native') {
        at.renderer += s.priv;
        at.rendererWs += s.ws;
      } else if (kind === 'GPU') {
        at.gpu += s.priv;
        at.gpuWs += s.ws;
      }
      byTime.set(s.t, at);
    }
    const points = [...byTime.values()].map((p) => ({ ...p, total: p.renderer + p.gpu, totalWs: p.rendererWs + p.gpuWs }));
    if (!points.length) return null;
    const mb = (v) => v / 1048576;
    const peak = (key) => mb(Math.max(...points.map((p) => p[key])));
    const last = points[points.length - 1];
    return {
      rendererMb: mb(last.renderer),
      gpuMb: mb(last.gpu),
      totalMb: mb(last.total),
      totalWsMb: mb(last.totalWs),
      peakRendererMb: peak('renderer'),
      peakGpuMb: peak('gpu'),
      peakTotalMb: peak('total'),
      peakTotalWsMb: peak('totalWs'),
      // Every process of the app: for Chrome also the browser, network and other utility processes.
      allMb: mb(last.all),
      allWsMb: mb(last.allWs),
      peakAllMb: peak('all'),
      peakAllWsMb: peak('allWs'),
    };
  }
}

// --- Numbers. ---

const sum = (xs) => xs.reduce((a, b) => a + b, 0);
function pct(xs, p) {
  if (!xs.length) return null;
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.max(0, Math.ceil((p / 100) * s.length) - 1))];
}
const round = (v, d = 2) => (v == null || !Number.isFinite(v) ? null : Math.round(v * 10 ** d) / 10 ** d);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function cpuByPid(browserCdp) {
  const { processInfo } = await browserCdp.send('SystemInfo.getProcessInfo');
  return new Map(processInfo.map((p) => [p.id, { type: p.type, ms: p.cpuTime * 1000 }]));
}

/** CPU milliseconds by process type between two snapshots; processes that ended are left out. */
function cpuDelta(a, b) {
  const out = { renderer: 0, gpu: 0, browser: 0, other: 0 };
  for (const [pid, { type, ms }] of b) {
    const d = ms - (a.get(pid)?.ms ?? 0);
    if (type === 'renderer') out.renderer += d;
    else if (type === 'GPU') out.gpu += d;
    else if (type === 'browser') out.browser += d;
    else out.other += d;
  }
  out.total = out.renderer + out.gpu + out.browser + out.other;
  for (const k of Object.keys(out)) out[k] = round(out[k], 1);
  return out;
}

async function perfMetrics(cdp) {
  const { metrics } = await cdp.send('Performance.getMetrics');
  return Object.fromEntries(metrics.map((m) => [m.name, m.value]));
}

// --- One run. ---

const FLAGS = [
  '--no-first-run',
  '--no-default-browser-check',
  '--disable-extensions',
  '--disable-sync',
  '--disable-default-apps',
  '--disable-background-networking',
  '--disable-component-update',
  // Nothing may slow a page down for being in the background or covered.
  '--disable-renderer-backgrounding',
  '--disable-backgrounding-occluded-windows',
  '--disable-background-timer-throttling',
  // Each wheel event scrolls at once, in every framework, rather than animating in the DOM only.
  '--disable-smooth-scrolling',
  '--disable-features=SpareRendererForSitePerProcess,Translate,MediaRouter,OptimizationHints',
  '--enable-precise-memory-info',
];
const VIEW = { width: 1280, height: 800 };

async function runOne(spec, opts, origin) {
  const { scene, fw, rows } = spec;
  const url = `${origin}/dist/${PAGE[fw]}.html?scene=${scene}&rows=${rows}`;
  const result = { ...spec, status: 'ok', phases: {} };
  const flags = [...FLAGS, `--window-size=${VIEW.width + 16},${VIEW.height + 140}`];
  if (opts.uncapped) flags.push('--disable-gpu-vsync', '--disable-frame-rate-limit');
  const browser = await puppeteer.launch({
    headless: opts.headless,
    args: flags,
    defaultViewport: { ...VIEW, deviceScaleFactor: opts.dpr },
    protocolTimeout: opts.timeout + 60_000,
  });
  const memory = new Memory();
  let crashed = false;
  try {
    const page = (await browser.pages())[0] ?? (await browser.newPage());
    const browserCdp = await browser.target().createCDPSession();
    const cdp = await page.createCDPSession();
    await cdp.send('Performance.enable');
    page.on('error', () => (crashed = true));
    const pageErrors = [];
    page.on('pageerror', (e) => pageErrors.push(String(e.message || e)));
    let bytes = 0;
    let gzipBytes = 0;
    page.on('response', async (response) => {
      try {
        const body = await response.buffer();
        bytes += body.length;
        gzipBytes += gzipSync(body).length;
      } catch {
        // Redirects and the like have no body.
      }
    });

    // Load: navigation to content on screen.
    const cpu0 = await cpuByPid(browserCdp);
    const wall0 = Date.now();
    await page.goto(url, { waitUntil: 'domcontentloaded', timeout: opts.timeout });
    await page.waitForFunction(() => window.__bench && (window.__bench.isReady || window.__bench.errors.length), {
      timeout: opts.timeout,
      polling: 50,
    });
    const marks = await page.evaluate(() => ({ ...__bench.marks, errors: __bench.errors }));
    if (marks.errors.length) throw new Error(marks.errors.join('; '));
    const cpu1 = await cpuByPid(browserCdp);
    await sleep(300);
    result.load = {
      readyMs: round(marks.readyMs, 1),
      dataMs: round(marks.dataMs, 1),
      wallMs: Date.now() - wall0,
      cpuMs: cpuDelta(cpu0, cpu1),
      bytes,
      gzipBytes,
    };

    // The processes to watch for memory, once the page's renderer exists.
    const types = new Map([...cpu1].map(([pid, { type }]) => [pid, type]));
    memory.start([...types.keys()]);
    const start = Date.now();
    await sleep(1000);

    let refresh = 1000 / 60;
    const phase = async (name, { frames = true } = {}, body = async () => ({})) => {
      const p0 = await cpuByPid(browserCdp);
      const m0 = await perfMetrics(cdp);
      const w0 = Date.now();
      await page.evaluate((f) => __bench.startRecording({ frames: f }), frames);
      const extra = (await body()) ?? {};
      const rec = await page.evaluate(() => __bench.stopRecording());
      const w1 = Date.now();
      const p1 = await cpuByPid(browserCdp);
      const m1 = await perfMetrics(cdp);
      const cpu = cpuDelta(p0, p1);
      const iv = rec.intervals;
      const dropped = sum(iv.map((dt) => Math.max(0, Math.round(dt / refresh) - 1)));
      const out = {
        wallMs: round(rec.wallMs, 0),
        cpuMs: cpu,
        cpuPct: round((cpu.total / rec.wallMs) * 100, 1),
        rendererPct: round((cpu.renderer / rec.wallMs) * 100, 1),
        mainThreadMs: round((m1.TaskDuration - m0.TaskDuration) * 1000, 1),
        scriptMs: round((m1.ScriptDuration - m0.ScriptDuration) * 1000, 1),
        layoutMs: round((m1.LayoutDuration - m0.LayoutDuration + m1.RecalcStyleDuration - m0.RecalcStyleDuration) * 1000, 1),
        appFrames: rec.appFrames,
        appFps: round(rec.appFrames / (rec.wallMs / 1000), 1),
        longTasks: rec.longTasks.length,
        longTaskMs: round(sum(rec.longTasks), 0),
        memory: memory.between(w0, w1, types),
        ...extra,
      };
      if (frames && iv.length) {
        out.frames = {
          fps: round(iv.length / (sum(iv) / 1000), 1),
          p50: round(pct(iv, 50)),
          p95: round(pct(iv, 95)),
          p99: round(pct(iv, 99)),
          max: round(Math.max(...iv)),
          dropped,
          droppedPct: round((dropped / (iv.length + dropped)) * 100, 1),
        };
      }
      if (rec.latency.length) {
        out.latency = { n: rec.latency.length, p50: round(pct(rec.latency, 50)), p95: round(pct(rec.latency, 95)), max: round(Math.max(...rec.latency)) };
      }
      if (rec.cpui.length) {
        out.cpuiFrameMs = { n: rec.cpui.length, p50: round(pct(rec.cpui, 50), 3), p95: round(pct(rec.cpui, 95), 3), max: round(Math.max(...rec.cpui), 3) };
      }
      result.phases[name] = out;
      return out;
    };

    // The display's frame interval, for counting dropped frames.
    const cal = await phase('calibrate', {}, () => sleep(1000));
    if (cal.frames) refresh = cal.frames.p50;
    result.refreshMs = round(refresh);

    // Idle: nothing happens, nothing should be drawn.
    await phase('idle', { frames: false }, () => sleep(3000));
    const heap = await perfMetrics(cdp);
    const extra = await page.evaluate(() => __bench.extra());
    result.memory = {
      afterLoad: result.phases.idle.memory,
      jsHeapMb: round(heap.JSHeapUsedSize / 1048576),
      wasmMb: round(extra.wasmBytes / 1048576),
      domNodes: extra.domNodes,
    };

    const center = { x: VIEW.width / 2, y: VIEW.height / 2 + 40 };
    const wheel = async (count, deltaY, gap) => {
      await page.mouse.move(center.x, center.y);
      for (let i = 0; i < count; i++) {
        await page.mouse.wheel({ deltaY });
        await sleep(gap);
      }
      await sleep(250);
    };

    if (scene === 'list' || scene === 'table' || scene === 'cards') {
      // Steady scrolling, 120 px per event at about 60 events a second.
      await phase('scroll', {}, () => wheel(120, 120, 16));
      await sleep(500);
      // Jumps of 3000 px: rows that were never built have to appear at once.
      await phase('jump', {}, () => wheel(30, 3000, 50));
      await sleep(500);
    }
    if (scene === 'table') {
      await phase('sort', {}, async () => {
        const times = [];
        for (let i = 0; i < 4; i++) {
          times.push(await page.evaluate((t) => __bench.act('sort', t), opts.timeout));
          await sleep(300);
        }
        return { sortMs: { all: times.map((t) => round(t, 1)), p50: round(pct(times, 50), 1), max: round(Math.max(...times), 1) } };
      });
      await sleep(500);
    }
    if (scene === 'cards') {
      // Every card changes on every frame.
      await phase('update', {}, async () => {
        await page.evaluate(() => __bench.control('update:on'));
        await sleep(3000);
        await page.evaluate(() => __bench.control('update:off'));
        await sleep(100);
      });
      await sleep(500);
      // Typing into the filter: each key filters all the cards.
      await phase('typing', {}, async () => {
        for (const key of 'project 12') {
          await page.keyboard.press(key === ' ' ? 'Space' : key);
          await sleep(120);
        }
        for (let i = 0; i < 10; i++) {
          await page.keyboard.press('Backspace');
          await sleep(120);
        }
        await sleep(200);
      });
      await sleep(500);
    }
    if (scene === 'chart') {
      // New data every frame: as many updates as the framework can draw.
      await phase('stream', {}, async () => {
        await page.evaluate(() => __bench.control('stream:on'));
        await sleep(5000);
        await page.evaluate(() => __bench.control('stream:off'));
        await sleep(100);
      });
    }

    result.memory.peak = memory.between(start, Date.now(), types);
    const errors = await page.evaluate(() => __bench.errors);
    if (errors.length || pageErrors.length) {
      result.status = 'error';
      result.error = [...errors, ...pageErrors].join('; ');
    }
  } catch (e) {
    result.status = crashed ? 'crash' : e.name === 'TimeoutError' || /timeout|no result within/i.test(e.message) ? 'timeout' : 'error';
    result.error = String(e.message || e).split('\n')[0];
  } finally {
    memory.stop();
    await browser.close().catch(() => {});
  }
  return result;
}

// --- One run of CPUI as a desktop app. ---

/** The same phases as runOne, with real OS input and the app's own frame reports. */
async function runNative(spec, opts, input, refresh) {
  const { scene, rows } = spec;
  const result = { ...spec, status: 'ok', phases: {}, refreshMs: round(refresh) };
  const memory = new Memory();
  let app;
  try {
    app = new NativeApp({ scene, rows, x: 40, y: 40, width: VIEW.width, height: VIEW.height });
    const wall0 = app.spawnedAt;
    const ready = await app.ready(opts.timeout);
    const win = await waitForWindow(input, app.pid, opts.timeout);
    if (win.w !== VIEW.width || win.h !== VIEW.height) result.note = `client area ${win.w}×${win.h}`;
    const loadCpu = await input.cpu(app.pid);
    result.load = {
      readyMs: round(ready.readyMs, 1),
      dataMs: round(ready.dataMs, 1),
      wallMs: Date.now() - wall0,
      cpuMs: { app: round(loadCpu, 1), total: round(loadCpu, 1) },
      bytes: exeSize.bytes,
      gzipBytes: exeSize.gzipBytes,
    };
    const types = new Map([[app.pid, 'native']]);
    memory.start([app.pid]);
    const start = Date.now();
    await sleep(1000);

    // Real input lands on the window: put the pointer in it and give it the keyboard.
    const center = { x: win.x + win.w / 2, y: win.y + win.h / 2 + 40 };
    await input.click(win.outer.x + win.outer.w / 2, win.outer.y + Math.max(8, (win.y - win.outer.y) / 2));
    await input.focus(app.pid);
    await input.move(center.x, center.y);
    await sleep(300);

    const phase = async (name, { frames = true } = {}, body = async () => ({})) => {
      const c0 = await input.cpu(app.pid);
      const w0 = Date.now();
      const events = [];
      const extra = (await body(events)) ?? {};
      const w1 = Date.now();
      const c1 = await input.cpu(app.pid);
      if (app.exited != null) throw new Error(`the app exited (${app.exited})`);
      const wallMs = w1 - w0;
      const cpu = c1 - c0;
      const drawn = app.framesBetween(w0, w1);
      const durations = drawn.map((f) => f.dur);
      // A frame that takes longer than a refresh misses one display refresh per refresh it spans.
      const dropped = sum(durations.map((d) => Math.max(0, Math.ceil(d / refresh) - 1)));
      const out = {
        wallMs,
        cpuMs: { app: round(cpu, 1), total: round(cpu, 1) },
        cpuPct: round((cpu / wallMs) * 100, 1),
        appFrames: drawn.length,
        appFps: round(drawn.length / (wallMs / 1000), 1),
        memory: memory.between(w0, w1, types),
        ...extra,
      };
      if (frames && durations.length) {
        out.frames = {
          fps: round(Math.min(drawn.length / (wallMs / 1000), 1000 / refresh), 1),
          dropped,
          droppedPct: round((dropped / (wallMs / refresh)) * 100, 1),
        };
      }
      if (durations.length) {
        out.cpuiFrameMs = { n: durations.length, p50: round(pct(durations, 50), 3), p95: round(pct(durations, 95), 3), max: round(Math.max(...durations), 3) };
      }
      // Latency: from sending each input event to the end of the first frame that started after
      // it, so includes it. (A frame already being drawn, such as the scrollbar fading, does not.)
      const latency = events.map((t) => drawn.find((f) => f.end - f.dur >= t)).map((f, i) => (f && f.end - events[i] < 1000 ? f.end - events[i] : null)).filter((v) => v != null);
      if (latency.length) out.latency = { n: latency.length, p50: round(pct(latency, 50)), p95: round(pct(latency, 95)), max: round(Math.max(...latency)) };
      result.phases[name] = out;
      return out;
    };

    await phase('calibrate', {}, () => sleep(1000));
    await phase('idle', { frames: false }, () => sleep(3000));
    result.memory = { afterLoad: result.phases.idle.memory };

    // CPUI scrolls 40 px per wheel line, and Windows sends one line per notch (120 units):
    // 3 notches for the 120 px steps and 75 for the 3000 px jumps that the browsers get.
    const wheel = async (events, count, px, gap) => {
      await input.move(center.x, center.y);
      for (let i = 0; i < count; i++) {
        events.push(await input.wheel(-(px / 40) * 120));
        await sleep(gap);
      }
      await sleep(250);
    };
    if (scene === 'list' || scene === 'table' || scene === 'cards') {
      await phase('scroll', {}, (events) => wheel(events, 120, 120, 16));
      await sleep(500);
      await phase('jump', {}, (events) => wheel(events, 30, 3000, 50));
      await sleep(500);
    }
    if (scene === 'table') {
      await phase('sort', {}, async () => {
        const times = [];
        for (let i = 0; i < 4; i++) {
          times.push(await app.act('sort', opts.timeout));
          await sleep(300);
        }
        return { sortMs: { all: times.map((t) => round(t, 1)), p50: round(pct(times, 50), 1), max: round(Math.max(...times), 1) } };
      });
      await sleep(500);
    }
    if (scene === 'cards') {
      await phase('update', {}, async () => {
        app.send('update:on');
        await sleep(3000);
        app.send('update:off');
        await sleep(100);
      });
      await sleep(500);
      // Typing into the filter, which has the keyboard focus: virtual keys, as a keyboard sends.
      await phase('typing', {}, async (events) => {
        for (const key of 'project 12') {
          events.push(await input.vk(key.toUpperCase().charCodeAt(0)));
          await sleep(120);
        }
        for (let i = 0; i < 10; i++) {
          events.push(await input.vk(0x08));
          await sleep(120);
        }
        await sleep(200);
      });
      await sleep(500);
    }
    if (scene === 'chart') {
      await phase('stream', {}, async () => {
        app.send('stream:on');
        await sleep(5000);
        app.send('stream:off');
        await sleep(100);
      });
    }
    result.memory.peak = memory.between(start, Date.now(), types);
    if (app.errors.length) {
      result.status = 'error';
      result.error = app.errors.join('; ');
    }
  } catch (e) {
    result.status = app?.exited != null ? 'crash' : /timeout|no result within|no frame/i.test(e.message) ? 'timeout' : 'error';
    result.error = String(e.message || e).split('\n')[0];
  } finally {
    memory.stop();
    app?.quit();
    await sleep(500);
  }
  return result;
}

/** The display's refresh interval in ms, from Windows (the native app has no rAF to time). */
function displayRefreshMs() {
  if (process.platform !== 'win32') return 1000 / 60;
  const r = spawnSync('powershell.exe', ['-NoProfile', '-Command', '(Get-CimInstance Win32_VideoController | Where-Object CurrentRefreshRate | Select-Object -First 1).CurrentRefreshRate'], { encoding: 'utf8' });
  const hz = Number(r.stdout.trim());
  return hz > 1 ? 1000 / hz : 1000 / 60;
}

// --- Main. ---

const opts = parseArgs(process.argv.slice(2));
const runs = plan(opts);
const native = runs.some((r) => r.fw === 'cpui-native');
const browser = runs.some((r) => r.fw !== 'cpui-native');
if (browser && !existsSync(join(bench, 'dist', 'svelte.html'))) {
  console.error('Build first: npm run build');
  process.exit(1);
}
// The native app is always rebuilt if its source changed: cargo does nothing otherwise.
if (native) buildNative();
const exeBytes = native ? readFileSync(exe) : null;
const exeSize = native ? { bytes: exeBytes.length, gzipBytes: gzipSync(exeBytes).length } : null;
const input = native ? new OsInput() : null;
await input?.ready;
const refreshMs = displayRefreshMs();
const server = await serve(bench);
const origin = `http://127.0.0.1:${server.address().port}`;
const probe = await puppeteer.launch({ headless: true });
const environment = {
  date: new Date().toISOString(),
  chrome: await probe.version(),
  os: `${os.type()} ${os.release()} (${os.arch()})`,
  cpu: os.cpus()[0]?.model?.trim(),
  cores: os.cpus().length,
  memoryGb: round(os.totalmem() / 1073741824, 1),
  node: process.version,
  viewport: `${VIEW.width}×${VIEW.height} at ${opts.dpr}x`,
  vsync: !opts.uncapped,
  headless: opts.headless,
  repeats: opts.repeats,
  flags: FLAGS,
  refreshMs: round(refreshMs),
  nativeExe: exeSize ? `cpui-bench-native, ${round(exeSize.bytes / 1048576, 1)} MB (${round(exeSize.gzipBytes / 1048576, 1)} MB gzip)` : null,
  scale: 'Windows display scale applies to the native app; keep it at 100% to match --dpr 1',
};
await probe.close();
console.log(`${runs.length} runs on ${environment.chrome}, ${environment.cpu}, ${environment.viewport}${opts.uncapped ? ', uncapped' : ''}`);

const results = [];
mkdirSync(join(bench, 'results'), { recursive: true });
const stamp = environment.date.replace(/[:.]/g, '-');
const save = () => {
  const data = { environment, results };
  writeFileSync(join(bench, 'results', `run-${stamp}.json`), JSON.stringify(data, null, 1));
  writeFileSync(join(bench, 'results', 'latest.json'), JSON.stringify(data, null, 1));
  writeReport(data, join(bench, 'results', 'report.html'));
};

const t0 = Date.now();
for (const [i, spec] of runs.entries()) {
  // Started anyway, a run too big for the memory would page to disk and stall the machine.
  const why = !opts.force && spec.fw !== 'blank' && tooBig(spec.fw, spec.scene, spec.rows);
  const r = why
    ? { ...spec, status: 'skipped', error: why }
    : spec.fw === 'cpui-native'
      ? await runNative(spec, opts, input, refreshMs)
      : await runOne(spec, opts, origin);
  results.push(r);
  const p = r.phases;
  const parts = [`[${i + 1}/${runs.length}]`, r.scene.padEnd(5), r.fw.padEnd(14), String(r.rows.toLocaleString()).padStart(14), `#${r.repeat + 1}`];
  if (r.status !== 'ok') parts.push(`${r.status.toUpperCase()}: ${r.error}`);
  else {
    parts.push(`ready ${r.load.readyMs} ms`, `mem ${round(r.memory.afterLoad?.allMb, 0)} MB`);
    const active = p.scroll ?? p.stream;
    if (active) parts.push(`${p.scroll ? 'scroll' : 'stream'} cpu ${active.cpuPct}%`, p.stream ? `${active.appFps} upd/s` : `${active.frames?.fps} fps`);
    if (p.sort) parts.push(`sort ${p.sort.sortMs.p50} ms`);
  }
  console.log(parts.join('  '));
  save();
}
server.close();
input?.close();
console.log(`Done in ${((Date.now() - t0) / 60000).toFixed(1)} min. Report: ${join(bench, 'results', 'report.html')}`);
