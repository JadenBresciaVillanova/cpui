// npm run charts:live: the ECharts gallery live, side by side with CPUI. Builds the CPUI side
// (bench/charts/live) for the browser into charts/live/pkg/, then serves charts/live.html with
// the charts' Vite config and opens it.
//
//   npm run charts:live                  build if changed, serve, open
//   npm run charts:live -- --no-open     serve without opening a browser
//   npm run charts:live -- --build-only  build, then stop
//
// Needs `rustup target add wasm32-unknown-unknown`, wasm-bindgen-cli of the version in the
// repository's Cargo.lock, and npm run charts:fetch for the examples.

import { execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdirSync, rmSync, statSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const bench = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const repo = resolve(bench, '..');
const out = join(bench, 'charts', 'live', 'pkg');
const exe = process.platform === 'win32' ? '.exe' : '';
const args = process.argv.slice(2);

function run(cmd, argv, opts = {}) {
  console.log(`> ${[cmd, ...argv].join(' ')}`);
  execFileSync(cmd, argv, { stdio: 'inherit', cwd: repo, ...opts });
}

/** A cargo-installed tool, from PATH or ~/.cargo/bin. */
function tool(name) {
  const home = process.env.CARGO_HOME || join(homedir(), '.cargo');
  const installed = join(home, 'bin', name + exe);
  return existsSync(installed) ? installed : name;
}

if (!existsSync(join(bench, 'charts', 'vendor', 'echarts'))) {
  console.error('No ECharts examples yet: run npm run charts:fetch first.');
  process.exit(1);
}

// Cargo rebuilds only what changed; bindgen and wasm-opt run only for a new module.
run(tool('cargo'), ['build', '--release', '--target', 'wasm32-unknown-unknown', '-p', 'cpui-chart-live']);
const wasm = join(repo, 'target', 'wasm32-unknown-unknown', 'release', 'cpui_chart_live.wasm');
const bg = join(out, 'cpui_chart_live_bg.wasm');
if (!existsSync(bg) || statSync(bg).mtimeMs < statSync(wasm).mtimeMs) {
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  run(tool('wasm-bindgen'), ['--target', 'web', '--no-typescript', '--out-dir', out, '--out-name', 'cpui_chart_live', wasm]);
  const before = statSync(bg).size;
  // The features rustc enables for this target; wasm-opt rejects them unless told.
  run(process.execPath, [
    join(bench, 'node_modules', 'binaryen', 'bin', 'wasm-opt'),
    '-O3',
    '--enable-bulk-memory',
    '--enable-sign-ext',
    '--enable-mutable-globals',
    '--enable-nontrapping-float-to-int',
    '--enable-multivalue',
    '--enable-reference-types',
    bg,
    '-o',
    bg,
  ]);
  console.log(`cpui_chart_live_bg.wasm: ${(before / 1e6).toFixed(2)} MB -> ${(statSync(bg).size / 1e6).toFixed(2)} MB after wasm-opt`);
} else {
  console.log('charts/live/pkg is up to date.');
}
if (args.includes('--build-only')) process.exit(0);

const vite = join(bench, 'node_modules', 'vite', 'bin', 'vite.js');
const viteArgs = [vite, '--config', 'charts/vite.config.js'];
if (!args.includes('--no-open')) viteArgs.push('--open', '/live.html');
const child = spawn(process.execPath, viteArgs, { stdio: 'inherit', cwd: bench });
child.on('exit', (code) => process.exit(code ?? 0));
