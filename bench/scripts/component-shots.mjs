// Sets CPUI's widgets beside shadcn-svelte's, pixel by pixel: screenshots a page of the built
// site (dist/svelte.html), draws the same scene with the native app's offscreen --snapshot, and
// writes both, their diff and the share of pixels that differ to results/shots/.
//
//   npm run build:web && npm run build:native
//   node scripts/component-shots.mjs [--scene components|controls|more] [--width 1280] [--height 800]
//
// <scene>-shadcn-svelte.png and <scene>-cpui-snapshot.png are the two renders,
// <scene>-diff.png marks where they differ (blue: CPUI darker, red: CPUI lighter) and
// <scene>-side.png sets them side by side.

import { spawnSync } from 'node:child_process';
import { createReadStream, existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, extname, join, normalize, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { PNG } from 'pngjs';
import puppeteer from 'puppeteer';

const bench = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const root = resolve(bench, '..');
const out = join(bench, 'results', 'shots');
mkdirSync(out, { recursive: true });
const arg = (name, fallback) => {
  const at = process.argv.indexOf(`--${name}`);
  return at > 0 ? process.argv[at + 1] : fallback;
};
const scene = arg('scene', 'components');
const width = Number(arg('width', 1280));
const height = Number(arg('height', { controls: 1000, more: 600 }[scene] ?? 800));

const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.ttf': 'font/ttf' };
const server = createServer((req, res) => {
  let file = join(bench, normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname)));
  if (existsSync(file) && statSync(file).isDirectory()) file = join(file, 'index.html');
  if (!existsSync(file)) return res.writeHead(404).end();
  res.writeHead(200, { 'content-type': types[extname(file)] || 'application/octet-stream' });
  createReadStream(file).pipe(res);
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const origin = `http://127.0.0.1:${server.address().port}`;

const web = join(out, `${scene}-shadcn-svelte.png`);
const browser = await puppeteer.launch({ headless: true, defaultViewport: { width, height } });
try {
  const page = await browser.newPage();
  page.on('pageerror', (e) => console.log(`page error: ${e.message}`));
  await page.goto(`${origin}/dist/svelte.html?scene=${scene}&rows=6`);
  await page.waitForFunction(() => window.__bench?.isReady, { timeout: 60000 });
  // Fonts and any entrance transitions settle.
  await new Promise((r) => setTimeout(r, 600));
  await page.screenshot({ path: web });
} finally {
  await browser.close();
  server.close();
}

const exe = join(root, 'target', 'release', process.platform === 'win32' ? 'cpui-bench-native.exe' : 'cpui-bench-native');
const snapshot = join(out, `${scene}-cpui-snapshot.png`);
const run = spawnSync(exe, ['--scene', scene, '--rows', '6', '--width', `${width}`, '--height', `${height}`, '--snapshot', snapshot], { stdio: 'inherit' });
if (run.status !== 0) throw new Error(`cpui-bench-native failed (${run.status})`);

const a = PNG.sync.read(readFileSync(web));
const b = PNG.sync.read(readFileSync(snapshot));
const [w, h] = [Math.min(a.width, b.width), Math.min(a.height, b.height)];
const diff = new PNG({ width: w, height: h });
const side = new PNG({ width: w * 2, height: h });
let off = 0;
for (let y = 0; y < h; y++) {
  for (let x = 0; x < w; x++) {
    const i = (y * a.width + x) * 4;
    const j = (y * b.width + x) * 4;
    const k = (y * w + x) * 4;
    const d = [0, 1, 2].map((c) => b.data[j + c] - a.data[i + c]);
    const far = d.some((v) => Math.abs(v) > 32);
    off += far;
    const lum = (a.data[i] + a.data[i + 1] + a.data[i + 2]) / 3;
    const faint = 255 - (255 - lum) * 0.25;
    const darker = d[0] + d[1] + d[2] < 0;
    diff.data.set(far ? (darker ? [40, 90, 255, 255] : [255, 60, 40, 255]) : [faint, faint, faint, 255], k);
    side.data.set(a.data.subarray(i, i + 4), (y * w * 2 + x) * 4);
    side.data.set(b.data.subarray(j, j + 4), (y * w * 2 + w + x) * 4);
  }
}
writeFileSync(join(out, `${scene}-diff.png`), PNG.sync.write(diff));
writeFileSync(join(out, `${scene}-side.png`), PNG.sync.write(side));
console.log(`${scene}: ${((100 * off) / (w * h)).toFixed(2)}% of pixels differ (results/shots/${scene}-diff.png)`);
