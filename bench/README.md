# CPUI vs shadcn-svelte vs ECharts

The same scenes built in each framework, given the same input and measured the same way. CPUI runs as the native desktop app it is built to be. shadcn-svelte and ECharts run in Svelte 5 in Chrome, the way they ship.

| Scene | CPUI (native) | shadcn-svelte | ECharts (Svelte) |
|---|---|---|---|
| Virtual list (1k–1M rows) | `ui.list` | TanStack Virtual + shadcn-svelte styling | – |
| Data table, sortable (1k–1M rows) | `ui.table` | shadcn-svelte data table (TanStack Table + Virtual) | – |
| Dashboard cards with filter (100–5k cards) | `ui.card`, `ui.progress`, `ui.switch`… | Card, Progress, Switch, Badge, Button, Input | – |
| Streaming line chart (1k–1M points) | drawn on a custom area, one batched stroke | shadcn-svelte chart (LayerChart, SVG) | canvas renderer in a Svelte component |
| Components (side by side only) | buttons, badges, switch, progress, input, card, table | the same shadcn-svelte components | – |
| Controls, More (side by side only) | the rest of CPUI's widgets that shadcn/ui has | the same shadcn-svelte components | – |

ECharts is a chart library, so it only appears in the chart scene. CPUI has no chart widget: its chart is drawn with `Frame::stroke`.

Also available, with `--all` or by name: CPUI's WebAssembly build in Chrome (`cpui`), shadcn/ui for React (`shadcn`) and plain-JS ECharts (`echarts`).

## Setup (once)

```powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130   # must match Cargo.lock
cd bench
npm install          # also downloads the Chrome the benchmark runs in
npm run build        # the native app (release), CPUI → WASM, then the pages → dist/
```

The native parts (`npm run compare`, and `cpui-native` in `npm run bench`) are Windows only: they drive the window with Windows input. Keep the display scale at 100% to match the browser's 1×.

## Watch them side by side

```powershell
npm run compare                                  # every app in its own window, plus a control page
npm run compare -- --scene table --rows 100000
npm run compare -- --scene list --rows 5m          # sizes take k, m and b
```

This opens each app in its own window, side by side at the same size: native CPUI, then shadcn-svelte, plus ECharts in the chart scene, each in its own Chrome. A control page opens beside or below them. Its buttons drive every app:

- **Scenes and sizes:** each change restarts the apps, one at a time.
- **Auto-scroll:** 5 seconds of real wheel input. The native window gets it from Windows, so this takes over the mouse pointer.
- **Sort, update every card, stream data.**
- **Together** or **One at a time:** one at a time gives each app 5 seconds alone and then lists the averages.

The control page shows the same numbers for every app, twice a second, all measured from outside the apps the same way:

- Ready, CPU, memory (private), working set, process count, and updates per second.
- CPU and memory count all of the app's processes. For a browser app, that includes its Chrome's browser, GPU and helper processes.
- CPUI also shows its frame time. A browser app also shows how busy its page's main thread is.

The control page's own Chrome isn't counted. Close it to quit everything.

Without the native app, for example with Live Server, `http://127.0.0.1:5500/bench/dist/compare.html` shows CPUI's WASM build in a pane beside the others in one tab. It shows frames, but not CPU or memory. `dist/index.html` lists every page and size.

`npm run shots` saves screenshots of every scene in every framework, native included, before and after interacting, to `results/shots/`.

The native app also draws a scene offscreen, in the pages' fonts and theme, to set beside their screenshots pixel by pixel. This works without a window, on any platform:

```powershell
cargo run --release -p cpui-web-bench --bin cpui-bench-native -- --scene components --rows 6 --snapshot components.png
# CPUI's own theme instead of shadcn's neutral one
cargo run --release -p cpui-web-bench --bin cpui-bench-native -- --scene components --rows 6 --snapshot components.png --theme cpui
```

`npm run shots:components -- --scene controls` does both sides at once: it screenshots the built shadcn-svelte page, draws CPUI's, and writes them, their diff and the two side by side to `results/shots/`, with the share of pixels that differ. The `components` scene holds the widgets the benchmark scenes use, `controls` checkboxes, radio groups, sliders, tabs, toggles, selects, text areas, alerts, avatars, keys, skeletons, separators and accordions, and `more` breadcrumbs, pagination, button groups and items, all from shadcn-svelte's nova style in `src/lib/components/ui/`.

## Measure

```powershell
npm run bench:quick                    # 2 sizes per scene, 1 repeat: about 5 minutes
npm run bench                          # every size, 3 repeats: 30–60 minutes
npm run bench -- --scenes chart --rows 1000,10000,100000 --repeats 5
npm run bench -- --all                 # also CPUI in WASM, shadcn/ui (React), ECharts (plain JS)
npm run bench -- --uncapped            # browsers without vsync
npm run bench -- --huge                # also 5M, 50M, 500M, 1B, 5B and 10B rows and points
npm run bench -- --scenes list --rows 5m,50m
```

Each run opens windows. Don't use the computer while it runs: your input, or other work on the machine, changes the numbers.

When it finishes, open **`results/report.html`**: one self-contained file. The raw numbers are in `results/latest.json`, and every run is kept as `results/run-<date>.json`. To rebuild the report from a saved run: `npm run report -- results/run-….json`.

## What's measured

| | CPUI (native) | Browser pages |
|---|---|---|
| Time to content | Launching the process to the first frame with the data | Navigation to the first frame with the data, fonts loaded |
| Download | The executable, fonts included (gzip) | Everything the page loaded (gzip), not the browser |
| CPU | The process, from Windows | Every Chrome process (renderer, GPU, browser, utilities), from Chrome |
| Memory | Private bytes and working set of the process | The same for every Chrome process; also what the page adds over a blank tab |
| Frames | CPUI's report of every frame it draws (`CPUI_FRAMES=1`) | `requestAnimationFrame` intervals |
| Input latency | Sending the input to the end of the frame that shows it | The event's timestamp to the end of the next frame |
| Updates/s | Frames drawn | Svelte effects run, ECharts renders |
| Failures | Crashes, timeouts and errors are recorded as results: they are the limits | |

Phases per run: idle (3 s) → scroll (120 × 120 px) → jump (30 × 3000 px) → sort (table) / update every card + type in the filter (cards) / stream (chart).

## How it's kept fair

- **Same data:** one seeded generator, written in both Rust ([cpui/src/scenes.rs](cpui/src/scenes.rs)) and JavaScript ([src/data.js](src/data.js)), produces identical rows.
- **Same font, layout and size:** both Inter files are embedded in CPUI and loaded with `@font-face` everywhere else. Widths and the 32 px row height match, and everything runs at a 1280×800 client area.
- **Same input:** the same scroll distances, keys and rates for every app.
  - The native app gets real input from Windows (`SendInput`): 3 wheel notches is 120 px in CPUI, at 40 px per line.
  - The pages get input through the DevTools protocol, with smooth scrolling and background throttling off.
- **Same work:**
  - Virtualized views build one screen of extra rows on each side.
  - Filters only recompute when the text changes.
  - Each update waits for the previous one to be drawn.
- **Whole apps:** a web app needs its browser, so its CPU and memory include every Chrome process. The report also shows what the page alone adds to Chrome.
- **Fresh processes:** every run starts a new native process or a new Chrome profile. The order of frameworks alternates between repeats.
- **Production builds:**
  - The native app: Rust `--release` with LTO.
  - The pages: Vite production builds of Svelte 5, shadcn-svelte as its CLI generates it, LayerChart, and ECharts imported piece by piece.

## Limitations

- **Two input paths:** Windows input for the native app, and DevTools input for the pages. Native latency starts before the input is sent, so it is measured the stricter way.
- **Frames end at different points:**
  - A native frame ends when its pixels are handed to the window.
  - A browser frame ends when the main thread finishes it, before Chrome's GPU process draws it.
  - Windows composites both afterwards, which isn't measured.
- **CPUI's scrollbar fades out** for a few frames after scrolling. That work counts in its CPU.
- **CPUI has no chart widget.** Its chart draws every point as a line segment through `Frame::stroke`. The stroke rasterizer sweeps rows and only tests segments near each row, on several threads. With 100,000 points, a frame takes about 20 ms natively on the test machine (it took 220 ms before the sweep). It still redraws every point each frame, with no decimation.
- **What only the DOM gives:** text selection, find-in-page, translation, extensions and links. Native CPUI has its own accessibility tree (AccessKit) and IME.
- Results are for one machine.

## Huge sizes

The list, table and chart also come in 5M, 50M, 500M, 1B, 5B and 10B rows or points: `--huge` or `--rows 5m,1b` in `npm run bench`, and the size menu in `npm run compare`.

Most of them don't fit in a computer's memory. The data alone takes about 160 bytes a row natively (220 a chart point), so 500M rows need about 80 GB and 10B rows about 1.5 TB. An app is only started if its estimated memory fits in 85% of what's free. Otherwise it is recorded as skipped, with the memory it would need: started anyway, it would page to disk and stall the machine. `--force` starts it anyway.

What happens at these sizes, found on the test machine:

- **Browser memory:** Chrome stops a page's JavaScript heap near 4 GB, which holds about 20M rows as objects. Past that the page crashes "out of memory". JavaScript arrays can't hold more than 4,294,967,295 items, so 5B and 10B rows fail at once.
- **Browser scrolling:** Chrome caps an element's height at 33,554,432 px. With 32 px rows, the shadcn-svelte list (TanStack Virtual) reaches row 1,048,576 at most: at 5M rows, its scrollbar ends there.
- **Browser table:** the shadcn-svelte data table (TanStack Table) at 5M rows wasn't ready within 120 s.
- **CPUI scrolling:** CPUI keeps scroll positions in 32-bit floats. Its list scrolls smoothly up to about 1M rows, then in growing steps (16 px at 5M, 128 px at 50M), and not at all from about 500M. From about 20M rows, `scroll_to_row` stops about 15 rows short of the end.
- **CPUI chart:** it draws every point each frame. At 5M points, a frame takes about 0.9 s.
