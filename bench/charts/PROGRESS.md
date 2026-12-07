# Chart parity: progress

CPUI's Rust renderers compared with the real chart libraries, example by example, by pixels and by time.

## How to run

From `bench/`:

```text
npm run charts:fetch     # example sources at pinned commits, into charts/vendor/
npm run charts:check     # every ECharts example in headless Chrome: screenshot + getOption() JSON
npm run charts:cpui      # CPUI renders each captured option, diffs it with the screenshot
```

Results are written to `charts/results/echarts/`:

| Path | Contents |
|---|---|
| `data/<name>.json` | the merged option from `getOption()`, which is CPUI's input |
| `shots/<name>.png` | ECharts at 800×560 |
| `cpui/<name>.png` | CPUI's render |
| `cpui/<name>.diff.png` | the diff: blue where CPUI is darker, red where it is lighter |
| `cpui/timings.json` | per example: `paintMs` (median of 7), `parseMs`, `mismatch` (share of pixels with a channel off by more than 32), `mae` |

The renderer is `crates/cpui-charts` (`echarts::Chart::parse(json)?.paint(frame, rect, font)`).

## ECharts: status (2026-12-05)

- **Gallery:** 377 examples. 301 have TypeScript sources, and 265 render in the harness. The 8 that fail need map files (`regions`, CDN paths, a 404).
- **Mismatch over the 265:**

| Mismatch | Examples |
|---|---|
| under 1% | 61 |
| under 2% | 82 |
| under 5% | 133 |
| under 10% | 176 |
| under 20% | 219 |

  The mean mismatch is 10.7%.
- **Paint time:** median 0.5 ms, p90 4 ms.
  - The largest data sets take longer: candlestick-large (200k candles) 470 ms, scatter-large (2×1M points) 200 ms, bar-large (500k bars) 140 ms.
  - These are drawn through `Coverage`, which rasterizes a large-mode path in one pass.
  - Most of the remaining time goes to reading the option, which happens again on every paint.

### Supported

- **Cartesian:**
  - Value, category, time and log axes, using ECharts' nice ticks, label intervals, label hiding, `onZero` and outerBounds/`containLabel` layout.
  - Line (smooth, step, area, stack), bar (stack, background, radius, labels), scatter, effectScatter, heatmap, candlestick, boxplot and pictorialBar (as bars).
  - Large mode for bars, scatter and candlesticks.
  - `dataZoom` windows (filter mode) and horizontal sliders with their data shadow.
  - Multiple grids and axes, referenced by index or id.
- **Other series:** pie (rose, padAngle, borderRadius, outside labels with label lines), funnel, gauge, radar, treemap (squarified, levels, color mapping, upper labels, breadcrumb) and sunburst (levels, palette lift, visualMap).
- **Components:** title, legend, toolbox icons, and visualMap colors (continuous and piecewise).
- **Data:** `series.data`, datasets (header rows, objects, `seriesLayoutBy`), `encode`, and flat typed arrays.

### Not yet

The worst remaining examples fall into these groups:

- Map, geo and SVG maps (`geo-*`, `map-*`): no geo or SVG map data.
- Calendar, matrix, sankey, chord, themeRiver, parallel (partial), graph layouts (force and circular), tree, custom series (`renderItem` is a function and does not survive `getOption`), and flame graphs.
- Rotated text: rotated axis labels, radial sunburst labels, and rotated pie labels.
- Function formatters, decals and patterns (`pie-pattern`), the visualMap and brush components, and vertical sliders.
- Screenshots taken mid-animation or on hover: for example, the treemap-simple breadcrumb shows the hovered node.

## LayerChart

Not started; ECharts came first, at the user's request. The harness (`charts-check.mjs --lib layerchart`) can already capture its examples.

## Live comparison (in progress)

`npm run charts:live` builds `bench/charts/live` (wasm, into `charts/live/pkg/`) and opens `charts/live.html`: the real ECharts example (iframe `ec.html`) beside CPUI drawing the same `getOption()` JSON, both interactive.

- Works: axis and item tooltips, axis pointers, legend toggles (hidden series leave stacks and extents), slider handles and window, wheel zoom and drag pan for inside zooms, toolbox restore and zoom back, pie hover growth, and a "Copy ECharts state → CPUI" button.
- cpui gained `custom_area(..).pointer_moves()`, so `ui()` runs on every pointer move over the area.
- Checked against ECharts: wheel factor (1.1 up to |deltaY| 100), zoom around the pointer, and drag pan math.
- Next:
  - Compare `state()` (wasm export) with `__chart.current().dataZoom` in a puppeteer test.
  - Hits for sunburst and radar.
  - Vertical sliders.
