// Screenshots of every scene in every framework, for checking that they show the same thing:
// results/shots/<scene>-<fw>.png. `npm run shots`; `-- --rows 1000` picks the size.
// Each scene is also captured after its interaction (scrolled, sorted, typed, streamed).
// The native CPUI app is captured from the screen, so its window must stay uncovered (Windows only).

import { spawnSync } from 'node:child_process';
import { createReadStream, existsSync, mkdirSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, extname, join, normalize, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer';
import { NativeApp, OsInput, waitForWindow } from './native.mjs';

const bench = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const out = join(bench, 'results', 'shots');
mkdirSync(out, { recursive: true });
const rowsArg = process.argv.indexOf('--rows');
const rows = rowsArg > 0 ? Number(process.argv[rowsArg + 1]) : 1000;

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

const scenes = {
  components: ['cpui-native', 'cpui', 'shadcn-svelte', 'shadcn'],
  list: ['cpui-native', 'cpui', 'shadcn-svelte', 'shadcn'],
  table: ['cpui-native', 'cpui', 'shadcn-svelte', 'shadcn'],
  cards: ['cpui-native', 'cpui', 'shadcn-svelte', 'shadcn'],
  chart: ['cpui-native', 'cpui', 'echarts-svelte', 'shadcn-svelte', 'echarts', 'shadcn'],
};
const PAGE = { cpui: 'cpui', shadcn: 'shadcn', echarts: 'echarts', 'shadcn-svelte': 'svelte', 'echarts-svelte': 'echarts-svelte' };
const native = process.platform === 'win32' ? new OsInput() : null;
await native?.ready;

/** Copies the window's client area from the screen into a PNG. */
function capture(rect, path) {
  const script =
    'Add-Type -AssemblyName System.Drawing; ' +
    `$b = New-Object System.Drawing.Bitmap ${rect.w}, ${rect.h}; $g = [System.Drawing.Graphics]::FromImage($b); ` +
    `$g.CopyFromScreen(${rect.x}, ${rect.y}, 0, 0, $b.Size); $b.Save('${path.replace(/'/g, "''")}', [System.Drawing.Imaging.ImageFormat]::Png)`;
  spawnSync('powershell.exe', ['-NoProfile', '-Command', script]);
}

async function shootNative(scene) {
  const app = new NativeApp({ scene, rows: scene === 'components' ? 6 : rows, x: 40, y: 40 });
  try {
    await app.ready(60000);
    const rect = await waitForWindow(native, app.pid, 10000);
    await native.focus(app.pid);
    await sleep(500);
    capture(rect, join(out, `${scene}-cpui-native.png`));
    if (scene === 'components') return;
    if (scene === 'chart') {
      app.send('stream:on');
      await sleep(1000);
      app.send('stream:off');
    } else if (scene === 'table') {
      await app.act('sort', 60000);
    } else if (scene === 'cards') {
      for (const key of 'PROJECT 1') await native.vk(key.charCodeAt(0));
    } else {
      await native.move(rect.x + rect.w / 2, rect.y + rect.h / 2 + 40);
      // 5 × 300 px, as the pages get: 7.5 notches of 40 px each.
      for (let i = 0; i < 5; i++) await native.wheel(-900);
    }
    await sleep(500);
    capture(rect, join(out, `${scene}-cpui-native-after.png`));
  } finally {
    app.quit();
    await sleep(500);
  }
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const browser = await puppeteer.launch({ headless: true, defaultViewport: { width: 1280, height: 800 } });
for (const [scene, fws] of Object.entries(scenes)) {
  for (const fw of fws) {
    if (fw === 'cpui-native') {
      if (native) {
        await shootNative(scene);
        console.log(`${scene} ${fw}`);
      }
      continue;
    }
    const page = await browser.newPage();
    page.on('pageerror', (e) => console.log(`${scene} ${fw}: ${e.message}`));
    await page.goto(`${origin}/dist/${PAGE[fw]}.html?scene=${scene}&rows=${scene === 'components' ? 6 : rows}`);
    await page.waitForFunction(() => window.__bench?.isReady, { timeout: 60000 });
    await sleep(300);
    await page.screenshot({ path: join(out, `${scene}-${fw}.png`) });
    if (scene === 'components') {
      await page.close();
      console.log(`${scene} ${fw}`);
      continue;
    } else if (scene === 'chart') {
      await page.evaluate(() => __bench.control('stream:on'));
      await sleep(1000);
      await page.evaluate(() => __bench.control('stream:off'));
    } else if (scene === 'table') {
      await page.evaluate(() => __bench.act('sort'));
    } else if (scene === 'cards') {
      for (const key of 'project 1') await page.keyboard.press(key === ' ' ? 'Space' : key);
    } else {
      await page.mouse.move(640, 440);
      for (let i = 0; i < 5; i++) await page.mouse.wheel({ deltaY: 300 });
    }
    await sleep(400);
    await page.screenshot({ path: join(out, `${scene}-${fw}-after.png`) });
    await page.close();
    console.log(`${scene} ${fw}`);
  }
}
await browser.close();
native?.close();
server.close();
console.log(`Screenshots in ${out}`);
