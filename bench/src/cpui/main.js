// The CPUI page: loads the WebAssembly module built by scripts/build-cpui.mjs into public/cpui/
// and starts the scene in the canvas #cpui.

import { scene, rows } from '../harness.js';

const base = new URL('./cpui/', location.href);
const mod = await import(/* @vite-ignore */ new URL('cpui_bench.js', base).href);
const wasm = await mod.default({ module_or_path: new URL('cpui_bench_bg.wasm', base) });

__bench.wasmMemory = () => wasm.memory.buffer.byteLength;
__bench.onAction = (name) => mod.action(name);
// The canvas takes the keyboard, as a focused text input would.
document.getElementById('cpui').focus();
mod.start(scene, rows);
