// The benchmark data, generated exactly as bench/cpui/src/lib.rs generates it: the same seeds,
// the same mulberry32 generator, the same fields. Every framework shows identical rows.

const FIRST = ['Ava', 'Ben', 'Chloe', 'Dan', 'Ella', 'Finn', 'Grace', 'Hugo', 'Iris', 'Jack', 'Kira', 'Leo', 'Mia', 'Noah', 'Olive', 'Paul'];
const LAST = ['Adams', 'Brown', 'Clark', 'Davis', 'Evans', 'Fisher', 'Green', 'Hall', 'Irwin', 'Jones', 'King', 'Lee', 'Moore', 'Nash', 'Owens', 'Price'];
export const STATUS = ['Active', 'Paused', 'Pending', 'Failed'];
const ROW_SEED = 0x2545f491;
const CHART_SEED = 0x9e3779b9;

function mulberry32(seed) {
  let a = seed | 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return (t ^ (t >>> 14)) >>> 0;
  };
}

export function makeRows(n) {
  const next = mulberry32(ROW_SEED);
  const rows = new Array(n);
  for (let i = 0; i < n; i++) {
    const r = next();
    const first = FIRST[r % 16];
    const last = LAST[(r >>> 4) % 16];
    const amount = (next() % 1000000) / 100;
    const id = i + 1;
    rows[i] = {
      id,
      name: `${first} ${last}`,
      email: `${first.toLowerCase()}.${last.toLowerCase()}${id}@example.com`,
      status: STATUS[(r >>> 8) % 4],
      statusIndex: (r >>> 8) % 4,
      amount,
      progress: (r >>> 12) % 100,
      enabled: ((r >>> 20) & 1) === 1,
    };
  }
  return rows;
}

/** A random walk of `n` points that drops its oldest 1% and adds as many on `advance`. */
export function makeSeries(n) {
  const next = mulberry32(CHART_SEED);
  let y = 0;
  const step = () => (y += ((next() % 2001) - 1000) / 1000);
  const ys = new Float32Array(n);
  for (let i = 0; i < n; i++) ys[i] = step();
  const series = {
    ys,
    first: 0,
    advance() {
      const k = Math.max(1, Math.floor(n / 100));
      ys.copyWithin(0, k);
      for (let i = n - k; i < n; i++) ys[i] = step();
      series.first += k;
    },
  };
  return series;
}

export const money = (amount) => `$${amount.toFixed(2)}`;
