// Builds bench/cpui for the browser into public/cpui/: cargo, then wasm-bindgen, then wasm-opt,
// as scripts/web.sh does for the examples. wasm-opt comes from the binaryen npm package, so the
// module is always optimized, as a shipped build would be.
//
// Needs `rustup target add wasm32-unknown-unknown` and wasm-bindgen-cli of the version in the
// repository's Cargo.lock.

import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, rmSync, statSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const bench = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const repo = resolve(bench, '..');
const out = join(bench, 'public', 'cpui');
const exe = process.platform === 'win32' ? '.exe' : '';

function run(cmd, args, opts = {}) {
  console.log(`> ${[cmd, ...args].join(' ')}`);
  execFileSync(cmd, args, { stdio: 'inherit', cwd: repo, ...opts });
}

/** A cargo-installed tool, from PATH or ~/.cargo/bin. */
function tool(name) {
  const home = process.env.CARGO_HOME || join(homedir(), '.cargo');
  const installed = join(home, 'bin', name + exe);
  return existsSync(installed) ? installed : name;
}

run(tool('cargo'), ['build', '--release', '--target', 'wasm32-unknown-unknown', '-p', 'cpui-web-bench']);
const wasm = join(repo, 'target', 'wasm32-unknown-unknown', 'release', 'cpui_bench.wasm');

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
run(tool('wasm-bindgen'), ['--target', 'web', '--no-typescript', '--out-dir', out, '--out-name', 'cpui_bench', wasm]);

// The features rustc enables for this target; wasm-opt rejects them unless told.
const bg = join(out, 'cpui_bench_bg.wasm');
const before = statSync(bg).size;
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
const after = statSync(bg).size;
console.log(`cpui_bench_bg.wasm: ${(before / 1e6).toFixed(2)} MB -> ${(after / 1e6).toFixed(2)} MB after wasm-opt`);
