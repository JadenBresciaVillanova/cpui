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

## ECharts: status (2026-12-07)

- **Gallery:** 377 examples. 301 have TypeScript sources, and 265 render in the harness. The 8 that fail need map files (`regions`, CDN paths, a 404).
- **Mismatch over the 265:**

| Mismatch | Examples |
|---|---|
| under 1% | 86 |
| under 2% | 116 |
| under 5% | 168 |
| under 10% | 203 |
| under 20% | 237 |

  The mean mismatch is 7.4%.
- **Paint time:** median 0.6 ms, p90 3.9 ms.
  - The largest data sets take longer: candlestick-large (200k candles) 470 ms, scatter-large (2×1M points) 200 ms, bar-large (500k bars) 140 ms.
  - These are drawn through `Coverage`, which rasterizes a large-mode path in one pass.
  - Most of the remaining time goes to reading the option, which happens again on every paint.

### Supported

- **Cartesian:**
  - Value, category, time and log axes, using ECharts' nice ticks, label intervals, label hiding, `onZero` and outerBounds/`containLabel` layout.
  - Turned axis labels (`axisLabel.rotate`), aligned as `innerTextLayout` aligns them, with end labels hidden by the overlap of their turned boxes.
  - Line (smooth, step, area, stack), bar (stack, background, radius, labels), scatter, effectScatter, heatmap, candlestick, boxplot and pictorialBar (as bars).
  - Large mode for bars, scatter and candlesticks.
  - `dataZoom` windows (filter mode) and horizontal sliders with their data shadow.
  - Multiple grids and axes, referenced by index or id.
- **Other series:** pie (rose, padAngle, borderRadius, outside labels with label lines), funnel, gauge, radar, treemap (squarified, levels, color mapping, upper labels, breadcrumb) and sunburst (levels, palette lift, visualMap).
- **Sankey:** `sankeyLayout` ported step by step: depths by topological order with the left, right and justify alignments; breadths in proportion to the values; 32 rounds of relaxation and collision; links ordered by the node at their other end. Levels, link colors (source, target, gradient), both orients, and labels drawn above every node. The seven examples differ by 0.02–3.6%; what remains is label text, mostly fonts.
- **Matrix:** the coordinate system and its component, as `MatrixModel` and `MatrixView` build them:
  - Header trees with their leaves first, values made up for unnamed cells, and levels sized by `levelSize`; headers without data take the series' values.
  - Merged cells (`mergeCells`) grown until no other merge cuts them; cell, header and corner styles, labels with `{name}`, `{value}` and `{coord}`, wrapping and truncation; borders and dividers drawn by z2 as zrender sorts them.
  - Heatmaps, scatters and pies placed in cells, and grids and titles laid out in them (`coordinateSystem: 'matrix'`).
  - Simple, covariance, pie, mini-bar-geo, correlation and graph differ by 0.01–2.9%. The worst left are mbti (48%, item decals and function labels), periodic-table and confusion (42% and 25%, custom series).
- **Calendar:** `Calendar` and `CalendarView` ported: ranges of a year, a month, a day or two dates; weeks in columns or rows from `firstDay`, cells sized by `cellSize` or shared out of the box; the lines between months and along the edges; the year, month and day names with their formatters and positions. Heatmaps fill the days less half the border, scatters sit at their centers, and pies are centered on the day their `center` names. Six of the nine examples differ by under 1.1%; effectscatter (9%) has `symbolSize` functions and ripples.
- **Components:** title, legend and toolbox icons.
- **visualMap:**
  - The continuous view: a gradient bar with its handles, their values and the ends' text, turned for each orient and side.
  - The piecewise view: pieces, categories or split extents, with their labels or the ends' text.
  - Colors, lightness, opacity and symbol sizes on bars, line symbols, scatter, heatmaps and sunbursts, from every map that targets a series. Pieces are sorted and their shared bounds settled as `reformIntervals` does it.
  - Lines and areas colored along x or y by the gradient `getVisualGradient` builds from the map's stops.
- **Data:**
  - `series.data`, datasets (header rows, objects, `seriesLayoutBy`), `encode`, and flat typed arrays.
  - Datasets by `datasetId`; the `filter` and `sort` transforms, and `ecStat:regression` with its formula label.
  - Default encodes as ECharts makes them: columns counted for each dataset and layout, the value way without a category axis, and the name and value columns of pies and funnels.
- **Labels:** series labels take zrender's colors: `#333` outside, and inside a gray picked by the fill's luminance.

### Not yet

The worst remaining examples fall into these groups:

- Map, geo and SVG maps (`geo-*`, `map-*`): no geo or SVG map data.
- Chord, themeRiver, parallel (partial), graph layouts (force and circular), tree, custom series (`renderItem` is a function and does not survive `getOption`), and flame graphs.
- Rotated text in series labels: radial sunburst labels, rotated bar and pie labels.
- Function formatters, decals and patterns (`pie-pattern`), the brush component, and vertical sliders.
- Labels' halo: zrender outlines outside labels in the background color.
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
