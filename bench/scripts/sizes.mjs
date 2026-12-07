// Row counts beyond the default sizes, how to write them, and whether this machine has the memory
// for them. A run that can't fit isn't started: it would page to disk and stall the machine, so it
// is recorded as skipped, with the memory it would need.

import { freemem } from 'node:os';

/** The huge sizes: `npm run bench -- --huge`, and in the compare page's size menu. */
export const HUGE = [5_000_000, 50_000_000, 500_000_000, 1_000_000_000, 5_000_000_000, 10_000_000_000];

/** Reads `5m`, `1b`, `10k`, `1e6`, `1_000_000` or `1000000`. */
export function parseSize(text) {
  const m = /^(\d+(?:\.\d+)?(?:e\d+)?)([kmb])?$/i.exec(String(text).trim().replace(/[_,]/g, ''));
  if (!m) throw new Error(`not a size: ${text} (use 1000, 50k, 5m or 1b)`);
  const unit = { k: 1e3, m: 1e6, b: 1e9 }[m[2]?.toLowerCase()] ?? 1;
  return Math.round(Number(m[1]) * unit);
}

/** 5000000 → "5M". */
export const short = (n) => (n >= 1e9 ? `${n / 1e9}B` : n >= 1e6 ? `${n / 1e6}M` : n >= 1e3 ? `${n / 1e3}k` : String(n));

const GB = 1024 ** 3;
// Bytes per row or point, measured at 5M: the native app's private bytes, and a page's JS heap.
const PER_ROW = {
  native: { list: 160, table: 165, cards: 2000, chart: 220 },
  browser: { list: 170, table: 400, cards: 4000, chart: 64 },
};
// Chrome stops a page's JS heap near 4 GB (it crashes with "out of memory"), so rows held as
// objects can't take more than that. Chart points are typed arrays, outside that heap.
const HEAP_LIMIT = 4.5 * GB;
const BASE = { native: 0.1 * GB, browser: 0.6 * GB };

/** The memory an app would need for `rows` of `scene`, in bytes. */
export function needed(fw, scene, rows) {
  const kind = fw === 'cpui-native' ? 'native' : 'browser';
  let bytes = (PER_ROW[kind][scene] ?? 200) * rows;
  if (kind === 'browser' && scene !== 'chart') bytes = Math.min(bytes, HEAP_LIMIT);
  return BASE[kind] + bytes;
}

/** Why `rows` of `scene` can't run in `fw` on this machine now, or null if it can. */
export function tooBig(fw, scene, rows) {
  const need = needed(fw, scene, rows);
  const free = freemem();
  if (need <= free * 0.85) return null;
  return `needs about ${(need / GB).toFixed(1)} GB of memory and ${(free / GB).toFixed(1)} GB is free`;
}
