// The measuring side of every benchmark page, loaded first by each of them, so that all three
// frameworks are measured by the same code.
//
// A page reports to it through `window.__bench`:
//   ready()        the scene's content is on screen (CPUI: its first drawn frame)
//   mark(name, ms) a timing it took itself, such as `dataMs`
//   applied(name)  an action asked with `act` has been rendered
//   appFrame()     it rendered one update (React commit, ECharts render; CPUI: a drawn frame)
//   onAction       set by the page: performs `sort`, `update:on|off` or `stream:on|off`
// The runner (scripts/run.mjs) drives it with startRecording / stopRecording / act / control.

const query = new URLSearchParams(location.search);
const fw = document.documentElement.dataset.fw;
export const scene = query.get('scene') || 'list';
export const rows = Math.max(1, Math.floor(Number(query.get('rows')) || 10000));

/** Resolves after the current task, with the time. */
const afterTask = () =>
  new Promise((resolve) => {
    const channel = new MessageChannel();
    channel.port1.onmessage = () => resolve(performance.now());
    channel.port2.postMessage(0);
  });

/** Resolves once the next frame's callbacks and rendering have run. */
export const afterFrame = () =>
  new Promise((resolve) => requestAnimationFrame(() => afterTask().then(resolve)));

const B = {
  fw,
  scene,
  rows,
  marks: {},
  isReady: false,
  appFrames: 0,
  errors: [],
  onAction: null,
  _rec: null,
  _waiting: null,
  _afterCpuiFrame: null,
  _readyCalled: false,
};
window.__bench = B;

addEventListener('error', (e) => B.errors.push(String(e.message || e)));
addEventListener('unhandledrejection', (e) => B.errors.push(String(e.reason)));

B.mark = (name, ms) => {
  B.marks[name] = ms;
};

B.ready = async () => {
  if (B._readyCalled) return;
  B._readyCalled = true;
  let t = await afterFrame();
  // Web fonts load once text is laid out; the content is ready when it shows in them. CPUI
  // carries its fonts in the module, so it never waits here.
  if (document.fonts.status !== 'loaded') {
    await document.fonts.ready;
    t = await afterFrame();
  }
  B.marks.readyMs = t;
  B.isReady = true;
};

B.appFrame = () => {
  B.appFrames++;
};

// CPUI reports each frame to `cpuiFrames` as [end, duration ms, drawn 0|1, damaged area].
// Nothing is stored: the push only counts and times frames.
if (fw === 'cpui') {
  const frames = [];
  frames.push = function (entry) {
    const [, duration, drawn] = entry;
    if (drawn) {
      B.appFrames++;
      if (!B._readyCalled) {
        B._readyCalled = true;
        B.marks.readyMs = performance.now();
        B.isReady = true;
      }
    }
    if (B._rec) B._rec.cpui.push(duration);
    const done = B._afterCpuiFrame;
    if (done) {
      B._afterCpuiFrame = null;
      done(performance.now());
    }
    return 0;
  };
  globalThis.cpuiFrames = frames;
}

/** Asks the page for `name` and resolves with the milliseconds until it was rendered. */
B.act = (name, timeout = 120000) =>
  new Promise((resolve, reject) => {
    const t0 = performance.now();
    const timer = setTimeout(() => {
      B._waiting = null;
      reject(new Error(`${name}: no result within ${timeout} ms`));
    }, timeout);
    B._waiting = {
      name,
      done: (t1) => {
        clearTimeout(timer);
        resolve(t1 - t0);
      },
    };
    B.onAction(name);
  });

B.applied = (name) => {
  const waiting = B._waiting;
  if (!waiting || waiting.name !== name) return;
  B._waiting = null;
  if (fw === 'cpui') {
    // Called while the frame is built; it is done once CPUI reports the frame.
    B._afterCpuiFrame = waiting.done;
  } else {
    // React calls this after its commit: include the browser's style and layout.
    void document.body.offsetHeight;
    waiting.done(performance.now());
  }
};

/** Starts or stops something continuous, such as `update:on`. `scroll:on` and `scroll:off` are
 * handled here, for the side-by-side page: 40 px per frame, reversing every 400 frames. */
B.control = (name) => {
  if (name === 'scroll:on') return startScroll();
  if (name === 'scroll:off') return (scrolling = false);
  B.onAction?.(name);
};

let scrolling = false;
/** The element that scrolls the content: the one with the most to scroll. */
function scroller() {
  let best = null;
  for (const el of document.querySelectorAll('*')) {
    const style = getComputedStyle(el);
    if (!/(auto|scroll)/.test(style.overflowY)) continue;
    const room = el.scrollHeight - el.clientHeight;
    if (room > 0 && (!best || room > best.scrollHeight - best.clientHeight)) best = el;
  }
  return best;
}
function startScroll() {
  if (scrolling) return;
  scrolling = true;
  const canvas = document.getElementById('cpui');
  const el = canvas ? null : scroller();
  let step = 0;
  const at = { clientX: innerWidth / 2, clientY: innerHeight / 2 + 40 };
  // CPUI scrolls the area under the pointer: put the pointer there first.
  canvas?.dispatchEvent(new PointerEvent('pointermove', { ...at, pointerId: 1, pointerType: 'mouse', isPrimary: true, bubbles: true }));
  const tick = () => {
    if (!scrolling) return;
    const dy = Math.floor(step++ / 400) % 2 ? -40 : 40;
    if (canvas) {
      // CPUI scrolls on wheel events, as a person would scroll it.
      canvas.dispatchEvent(
        new WheelEvent('wheel', { deltaY: dy, deltaMode: 0, clientX: innerWidth / 2, clientY: innerHeight / 2 + 40, bubbles: true, cancelable: true }),
      );
    } else if (el) {
      el.scrollTop += dy;
    }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
}

// --- Recording: frames, input latency, long tasks. ---

/** Input latency: from the event to the end of the next frame. Passive, so that scrolling
 * stays on the compositor where the browser can do that. */
const onInput = (e) => {
  const rec = B._rec;
  if (!rec) return;
  const t0 = e.timeStamp;
  afterFrame().then((t1) => {
    if (B._rec === rec) rec.latency.push(t1 - t0);
  });
};
addEventListener('wheel', onInput, { capture: true, passive: true });
addEventListener('keydown', onInput, { capture: true, passive: true });

if (typeof PerformanceObserver !== 'undefined') {
  try {
    new PerformanceObserver((list) => {
      if (!B._rec) return;
      for (const entry of list.getEntries()) B._rec.longTasks.push(entry.duration);
    }).observe({ type: 'longtask' });
  } catch {
    // Not supported: no long task numbers.
  }
}

/** Starts a phase. `frames` runs a requestAnimationFrame loop to time the browser's frames;
 * an idle phase leaves it off, since the loop itself keeps the browser producing frames. */
B.startRecording = ({ frames = true } = {}) => {
  const rec = {
    t0: performance.now(),
    raf: [],
    latency: [],
    cpui: [],
    longTasks: [],
    appFrames0: B.appFrames,
  };
  B._rec = rec;
  if (frames) {
    const loop = (t) => {
      if (B._rec !== rec) return;
      rec.raf.push(t);
      requestAnimationFrame(loop);
    };
    requestAnimationFrame(loop);
  }
};

B.stopRecording = async () => {
  const rec = B._rec;
  // Let latencies of the last events land.
  await afterFrame();
  B._rec = null;
  if (!rec) return null;
  const intervals = [];
  for (let i = 1; i < rec.raf.length; i++) intervals.push(rec.raf[i] - rec.raf[i - 1]);
  return {
    wallMs: performance.now() - rec.t0,
    intervals,
    latency: rec.latency,
    cpui: rec.cpui,
    longTasks: rec.longTasks,
    appFrames: B.appFrames - rec.appFrames0,
  };
};

/** What the page holds besides the JS heap. */
B.extra = () => ({
  domNodes: document.getElementsByTagName('*').length,
  wasmBytes: B.wasmMemory ? B.wasmMemory() : 0,
});

// --- Live numbers for looking at a page by hand: ?hud shows them on the page, ?watch only
// keeps them in __bench.live (the side-by-side page reads them). Off in benchmark runs, since
// the frame loop that counts frames costs something itself. ---

if (query.has('hud') || query.has('watch')) {
  let hud = null;
  if (query.has('hud')) {
    hud = document.createElement('div');
    hud.style.cssText =
      'position:fixed;right:8px;bottom:8px;z-index:99999;font:12px/1.4 ui-monospace,monospace;' +
      'background:rgba(0,0,0,.75);color:#fff;padding:6px 8px;border-radius:6px;pointer-events:none;white-space:pre';
    addEventListener('DOMContentLoaded', () => document.body.appendChild(hud));
  }
  let frames = 0;
  let app0 = 0;
  let last = performance.now();
  let worst = 0;
  let prev = last;
  let busy = 0;
  const loop = (t) => {
    frames++;
    worst = Math.max(worst, t - prev);
    prev = t;
    requestAnimationFrame(loop);
  };
  requestAnimationFrame(loop);
  // Main-thread time taken by long tasks, where the browser reports them.
  try {
    new PerformanceObserver((list) => {
      for (const e of list.getEntries()) busy += e.duration;
    }).observe({ type: 'longtask' });
  } catch {
    // Not supported.
  }
  B.live = {};
  setInterval(() => {
    const now = performance.now();
    const s = (now - last) / 1000;
    B.live = {
      readyMs: B.marks.readyMs,
      dataMs: B.marks.dataMs,
      fps: frames / s,
      worstMs: worst,
      updates: (B.appFrames - app0) / s,
      longTaskPct: (busy / (now - last)) * 100,
      heapMb: performance.memory ? performance.memory.usedJSHeapSize / 1048576 : null,
      ...B.extra(),
    };
    if (hud) {
      const ready = B.marks.readyMs ? `${B.marks.readyMs.toFixed(0)} ms` : '…';
      hud.textContent =
        `${fw} · ${scene} · ${rows.toLocaleString()}\n` +
        `ready ${ready}  data ${B.marks.dataMs?.toFixed(0) ?? '–'} ms\n` +
        `browser ${B.live.fps.toFixed(0)} fps  worst ${worst.toFixed(0)} ms\n` +
        `updates ${B.live.updates.toFixed(0)}/s`;
    }
    frames = 0;
    worst = 0;
    busy = 0;
    app0 = B.appFrames;
    last = now;
  }, 500);
}

// The blank page has nothing to wait for.
if (fw === 'blank') B.ready();
