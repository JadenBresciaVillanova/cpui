// CPUI as a desktop app: launches target/release/cpui-bench-native, reads its reports, and gives
// it real input through the operating system (Windows SendInput), the way a user's mouse and
// keyboard would.
//
// The app prints `mark <name> <ms>` and `applied <name> <epoch ms>` on stdout and, with
// CPUI_FRAMES=1, `cpui-frame <end epoch ms> <duration ms> <drawn> <damaged>` on stderr for every
// frame. Commands (`sort`, `update:on`, `stream:on`, `quit`…) go to its stdin.

import { spawn, spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { join, resolve } from 'node:path';

export const repo = resolve(import.meta.dirname, '..', '..');
export const exe = join(repo, 'target', 'release', process.platform === 'win32' ? 'cpui-bench-native.exe' : 'cpui-bench-native');

/** Builds the native app with full optimizations, if needed (cargo decides). */
export function buildNative() {
  const r = spawnSync('cargo', ['build', '--release', '-p', 'cpui-web-bench', '--bin', 'cpui-bench-native'], { cwd: repo, stdio: 'inherit', shell: process.platform === 'win32' });
  if (r.status !== 0) throw new Error('cargo build of cpui-bench-native failed');
}

export class NativeApp {
  frames = [];
  marks = {};
  applied = [];
  errors = [];
  exited = null;
  #waiters = [];
  #frameWaiters = [];

  /** Starts `scene` with `rows`, the window at (x, y), its layout `width` × `height` shown at `zoom`. */
  constructor({ scene, rows, x = 0, y = 0, width = 1280, height = 800, zoom = 1 }) {
    if (!existsSync(exe)) throw new Error(`missing ${exe}: run npm run build:native`);
    this.spawnedAt = Date.now();
    this.child = spawn(exe, ['--scene', scene, '--rows', String(rows), '--x', String(x), '--y', String(y), '--width', String(width), '--height', String(height), '--zoom', String(zoom)], {
      env: { ...process.env, CPUI_FRAMES: '1' },
      stdio: ['pipe', 'pipe', 'pipe'],
      windowsHide: false,
    });
    this.pid = this.child.pid;
    lines(this.child.stdout, (line) => {
      const [kind, name, value] = line.split(' ');
      if (kind === 'mark') this.marks[name] = Number(value);
      else if (kind === 'applied') {
        const a = { name, at: Number(value) };
        this.applied.push(a);
        this.#waiters = this.#waiters.filter((w) => (w.name === name ? (w.done(a), false) : true));
      }
    });
    lines(this.child.stderr, (line) => {
      if (!line.startsWith('cpui-frame ')) {
        if (line.trim()) this.errors.push(line.trim());
        return;
      }
      const [, end, dur, drawn, damaged] = line.split(' ');
      const f = { end: Number(end), dur: Number(dur), drawn: drawn === '1', damaged: Number(damaged) };
      this.frames.push(f);
      if (f.drawn) this.#frameWaiters = this.#frameWaiters.filter((w) => (f.end >= w.after ? (w.done(f), false) : true));
    });
    this.child.on('exit', (code) => {
      this.exited = code ?? 'killed';
      const why = this.errors.at(-1);
      for (const w of [...this.#waiters, ...this.#frameWaiters]) w.fail(new Error(`app exited (${this.exited})${why ? `: ${why}` : ''}`));
    });
  }

  send(command) {
    this.child.stdin.write(command + '\n');
  }

  /** The first drawn frame that ends at or after `after` (epoch ms). */
  drawnFrame(after, timeout) {
    const f = this.frames.find((x) => x.drawn && x.end >= after);
    if (f) return Promise.resolve(f);
    return withTimeout(new Promise((done, fail) => this.#frameWaiters.push({ after, done, fail })), timeout, 'no frame');
  }

  /** Resolves when the app has drawn its first frame with content. */
  async ready(timeout) {
    const f = await this.drawnFrame(0, timeout);
    return { readyMs: f.end - this.spawnedAt, dataMs: this.marks.dataMs };
  }

  /** Sends `name` and resolves with milliseconds from sending to the frame that showed it. */
  async act(name, timeout) {
    const t0 = Date.now();
    const applied = withTimeout(new Promise((done, fail) => this.#waiters.push({ name, done, fail })), timeout, `no result within ${timeout} ms`);
    this.send(name);
    const a = await applied;
    const f = await this.drawnFrame(a.at, timeout);
    return f.end - t0;
  }

  /** Drawn frames and latency samples between two epoch times. */
  framesBetween(t0, t1) {
    return this.frames.filter((f) => f.drawn && f.end >= t0 && f.end <= t1);
  }

  quit() {
    if (this.exited != null) return;
    try {
      this.send('quit');
    } catch {
      // Already closed.
    }
    setTimeout(() => this.child.kill(), 1000).unref();
  }
}

function lines(stream, each) {
  let rest = '';
  stream.setEncoding('utf8');
  stream.on('data', (chunk) => {
    const parts = (rest + chunk).split(/\r?\n/);
    rest = parts.pop();
    for (const p of parts) each(p);
  });
}

function withTimeout(promise, ms, message) {
  let timer;
  return Promise.race([promise, new Promise((_, fail) => (timer = setTimeout(() => fail(new Error(message)), ms)))]).finally(() => clearTimeout(timer));
}

// --- Operating-system input and process stats, through one long-lived PowerShell. ---

const HELPER = String.raw`
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
public static class BenchInput {
  [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy, mouseData, dwFlags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort vk, scan; public int flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Explicit)] struct UNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
  [StructLayout(LayoutKind.Sequential)] struct INPUT { public int type; public UNION u; }
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int x, y; }
  delegate bool EnumProc(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern uint SendInput(uint n, INPUT[] i, int size);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr p);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
  [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);
  static BenchInput() { SetProcessDPIAware(); timeBeginPeriod(1); }
  public static double Now() { return (DateTime.UtcNow - new DateTime(1970, 1, 1)).TotalMilliseconds; }
  public static IntPtr Find(int pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, p) => { uint id; GetWindowThreadProcessId(h, out id); if (id == pid && IsWindowVisible(h)) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
  }
  public static string Rect(int pid) {
    IntPtr h = Find(pid); if (h == IntPtr.Zero) return "none";
    RECT c; GetClientRect(h, out c); POINT p = new POINT(); ClientToScreen(h, ref p); RECT w; GetWindowRect(h, out w);
    return p.x + " " + p.y + " " + (c.r - c.l) + " " + (c.b - c.t) + " " + w.l + " " + w.t + " " + w.r + " " + w.b;
  }
  public static string Focus(int pid) { IntPtr h = Find(pid); return h != IntPtr.Zero && SetForegroundWindow(h) ? "ok" : "fail"; }
  static void Send(INPUT[] i) { SendInput((uint)i.Length, i, Marshal.SizeOf(typeof(INPUT))); }
  static INPUT Mouse(int flags, int data) { INPUT i = new INPUT(); i.type = 0; i.u.mi.dwFlags = flags; i.u.mi.mouseData = data; return i; }
  static INPUT Key(ushort vk, ushort scan, int flags) { INPUT i = new INPUT(); i.type = 1; i.u.ki.vk = vk; i.u.ki.scan = scan; i.u.ki.flags = flags; return i; }
  public static double Move(int x, int y) { SetCursorPos(x, y); return Now(); }
  public static double Wheel(int delta) { double t = Now(); Send(new INPUT[] { Mouse(0x0800, delta) }); return t; }
  public static double Button(int x, int y, bool down) { SetCursorPos(x, y); double t = Now(); Send(new INPUT[] { Mouse(down ? 0x0002 : 0x0004, 0) }); return t; }
  public static double Click(int x, int y) { SetCursorPos(x, y); double t = Now(); Send(new INPUT[] { Mouse(0x0002, 0), Mouse(0x0004, 0) }); return t; }
  public static double Vk(ushort vk) { double t = Now(); Send(new INPUT[] { Key(vk, 0, 0), Key(vk, 0, 2) }); return t; }
  public static double Char(char c) { double t = Now(); Send(new INPUT[] { Key(0, c, 4), Key(0, c, 6) }); return t; }
  // count wheel events of delta at (x, y), one every interval ms, reversing direction every 400.
  public static string WheelRun(int x, int y, int count, int delta, double interval) {
    SetCursorPos(x, y); var clock = Stopwatch.StartNew();
    for (int i = 0; i < count; i++) {
      while (clock.Elapsed.TotalMilliseconds < i * interval) System.Threading.Thread.Sleep(1);
      Send(new INPUT[] { Mouse(0x0800, (i / 400) % 2 == 1 ? -delta : delta) });
    }
    return "done";
  }
  public static string Mem(int pid) { try { var p = Process.GetProcessById(pid); p.Refresh(); return p.PrivateMemorySize64 + " " + p.WorkingSet64; } catch { return "none"; } }
  public static string Cpu(int pid) { try { var p = Process.GetProcessById(pid); p.Refresh(); return p.TotalProcessorTime.TotalMilliseconds.ToString(System.Globalization.CultureInfo.InvariantCulture); } catch { return "none"; } }
}
`;

/** Real mouse and keyboard input, window lookup and process CPU time, on Windows. */
export class OsInput {
  #child;
  #queue = [];
  #rest = '';

  constructor() {
    if (process.platform !== 'win32') throw new Error('native input is implemented for Windows only');
    const script =
      `Add-Type -TypeDefinition @'\n${HELPER}\n'@\n` +
      `[Console]::Out.WriteLine('ready'); [Console]::Out.Flush()\n` +
      `while ($null -ne ($line = [Console]::In.ReadLine())) { $a = $line.Split(' '); $r = switch ($a[0]) {\n` +
      ` 'rect' { [BenchInput]::Rect([int]$a[1]) } 'focus' { [BenchInput]::Focus([int]$a[1]) }\n` +
      ` 'move' { [BenchInput]::Move([int]$a[1], [int]$a[2]) } 'wheel' { [BenchInput]::Wheel([int]$a[1]) }\n` +
      ` 'click' { [BenchInput]::Click([int]$a[1], [int]$a[2]) } 'down' { [BenchInput]::Button([int]$a[1], [int]$a[2], $true) } 'up' { [BenchInput]::Button([int]$a[1], [int]$a[2], $false) } 'vk' { [BenchInput]::Vk([uint16]$a[1]) }\n` +
      ` 'char' { [BenchInput]::Char([char][int]$a[1]) } 'cpu' { [BenchInput]::Cpu([int]$a[1]) } 'mem' { [BenchInput]::Mem([int]$a[1]) }\n` +
      ` 'wheelrun' { [BenchInput]::WheelRun([int]$a[1], [int]$a[2], [int]$a[3], [int]$a[4], [double]::Parse($a[5], [Globalization.CultureInfo]::InvariantCulture)) }\n` +
      ` default { 'unknown' } }; [Console]::Out.WriteLine([string]::Format([Globalization.CultureInfo]::InvariantCulture, '{0}', $r)); [Console]::Out.Flush() }`;
    const encoded = Buffer.from(script, 'utf16le').toString('base64');
    this.#child = spawn('powershell.exe', ['-NoProfile', '-NonInteractive', '-EncodedCommand', encoded], { stdio: ['pipe', 'pipe', 'ignore'] });
    this.ready = new Promise((done) => this.#queue.push(done));
    this.#child.stdout.setEncoding('utf8');
    this.#child.stdout.on('data', (chunk) => {
      const parts = (this.#rest + chunk).split(/\r?\n/);
      this.#rest = parts.pop();
      for (const p of parts) this.#queue.shift()?.(p.trim());
    });
  }

  #call(line) {
    return new Promise((done) => {
      this.#queue.push(done);
      this.#child.stdin.write(line + '\n');
    });
  }

  /** The client area's screen position and size, and the outer window rectangle. */
  async rect(pid) {
    const r = await this.#call(`rect ${pid}`);
    if (r === 'none') return null;
    const [x, y, w, h, l, t, rr, b] = r.split(' ').map(Number);
    return { x, y, w, h, outer: { x: l, y: t, w: rr - l, h: b - t } };
  }
  focus(pid) { return this.#call(`focus ${pid}`); }
  async move(x, y) { return Number(await this.#call(`move ${Math.round(x)} ${Math.round(y)}`)); }
  /** One wheel event; `delta` in Windows units, 120 per notch, negative scrolls down. */
  async wheel(delta) { return Number(await this.#call(`wheel ${Math.round(delta)}`)); }
  async click(x, y) { return Number(await this.#call(`click ${Math.round(x)} ${Math.round(y)}`)); }
  /** Presses or releases the left button at (x, y), for drags. */
  async button(x, y, down) { return Number(await this.#call(`${down ? 'down' : 'up'} ${Math.round(x)} ${Math.round(y)}`)); }
  async vk(code) { return Number(await this.#call(`vk ${code}`)); }
  async char(c) { return Number(await this.#call(`char ${c.charCodeAt(0)}`)); }
  /** CPU time of a process in milliseconds, user and kernel. */
  async cpu(pid) {
    const r = await this.#call(`cpu ${pid}`);
    return r === 'none' ? null : Number(r);
  }

  /** Private bytes and working set of a process, in bytes. */
  async mem(pid) {
    const r = await this.#call(`mem ${pid}`);
    if (r === 'none') return null;
    const [priv, ws] = r.split(' ').map(Number);
    return { priv, ws };
  }
  /** `count` wheel events of `delta` at (x, y), one per `interval` ms, reversing every 400. */
  wheelRun(x, y, count, delta, interval) {
    return this.#call(`wheelrun ${Math.round(x)} ${Math.round(y)} ${count} ${Math.round(delta)} ${interval}`);
  }

  close() {
    this.#child.stdin.end();
    this.#child.kill();
  }
}

/** Waits for the window of `pid` to appear. */
export async function waitForWindow(input, pid, timeout) {
  const end = Date.now() + timeout;
  while (Date.now() < end) {
    const r = await input.rect(pid);
    if (r && r.w > 0) return r;
    await new Promise((d) => setTimeout(d, 50));
  }
  throw new Error('the window did not appear');
}
