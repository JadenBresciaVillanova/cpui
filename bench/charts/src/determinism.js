// The same data on every load and in both apps: a seeded Math.random and a fixed "now".
// Imported before any example.

const params = new URLSearchParams(location.search);

let seed = Number(params.get('seed') ?? 1) >>> 0;
Math.random = () => {
  // mulberry32
  seed = (seed + 0x6d2b79f5) | 0;
  let t = seed;
  t = Math.imul(t ^ (t >>> 15), t | 1);
  t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};

// Noon UTC, so that the calendar day is the same in every time zone the harness runs in.
const NOW = Date.UTC(2026, 0, 15, 12);
const RealDate = Date;
class FixedDate extends RealDate {
  constructor(...args) {
    if (args.length === 0) super(NOW);
    else super(...args);
  }
  static now() {
    return NOW;
  }
}
globalThis.Date = FixedDate;
