//! Grids: cartesian axes and the series drawn on them.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use cpui_render::{Color, Path, Rect};

use super::draw::{
    Align, Coverage, Ctx, LineStyle, VAlign, corners_intersect, crisp, inner_text_layout, radii,
    rects_intersect, turned_box, turned_corners,
};
use super::interact::{Hit, Shape, SliderSpot, Spot};
use super::layout;
use super::number::percent;
use super::scale::{Kind, Nice, Scale};
use super::style::{Fill, TextStyle, color_of, label_color};
use super::symbol;
use super::visualmap::{VisualMap, lerp_colors};
use super::{Cell, Series, data_color, time};
use crate::json::Value;

/// The axes a data zoom controls, by dimension and index.
type ZoomAxes = Vec<(Dim, usize)>;

/// A label to draw once the marks are: text, anchor, alignment and style.
type PlacedText = (String, (f32, f32), Align, VAlign, TextStyle);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dim {
    X,
    Y,
}

/// A tick label of an axis.
#[derive(Debug, Clone)]
struct Label {
    /// Tick value (category index, data value, or power for log scales).
    tick: f64,
    text: String,
    /// The smallest upright rectangle around the label, turned or not.
    rect: Rect,
    /// The point the label is aligned on and turned about.
    at: (f32, f32),
    align: Align,
    valign: VAlign,
    /// Radians, counterclockwise on screen.
    rotation: f32,
    /// Width and height before the turn.
    size: (f32, f32),
    shown: bool,
    off_interval: bool,
}

impl Label {
    /// `labelIntersect`: whether two labels overlap by more than `touch`, tested on their
    /// turned boxes unless both are upright.
    fn intersects(&self, other: &Label, touch: f32) -> bool {
        if !rects_intersect(self.rect, other.rect, touch) {
            return false;
        }
        let upright = |l: &Label| l.rotation.sin().abs() < 1e-5;
        if upright(self) && upright(other) {
            return true;
        }
        corners_intersect(&self.corners(), &other.corners(), touch)
    }

    fn corners(&self) -> [(f32, f32); 4] {
        let (w, h) = self.size;
        turned_corners(self.at, w, h, self.align, self.valign, self.rotation)
    }
}

/// An axis of a grid.
pub struct Axis<'o> {
    opt: &'o Value,
    dim: Dim,
    grid: usize,
    /// "bottom", "top", "left" or "right".
    position: &'static str,
    pub scale: Scale,
    on_band: bool,
    inverse: bool,
    /// Pixel ends: left and right for x, bottom and top for y.
    span: [f32; 2],
    /// Where the axis line is: y of an x axis, x of a y axis.
    line_at: f32,
    /// Where labels and the name are, apart from `line_at` when the line sits on zero.
    label_at: f32,
    /// Label interval on a category axis.
    interval: usize,
    show: bool,
    line_auto: bool,
    tick_auto: bool,
    labels: Vec<Label>,
    /// Whether the axis collected its categories from the data.
    collect: bool,
    /// Data extent across series.
    data: [f64; 2],
    /// Whether a bar series has this as its value axis.
    has_bars: bool,
    /// Category positions by name, for reading data.
    index: HashMap<String, usize>,
    /// How many categories `index` covers.
    indexed: usize,
    /// The window a data zoom shows, in data values, and whether it filters the data.
    window: Option<([f64; 2], bool)>,
}

impl Axis<'_> {
    /// The index of category `s`, indexing the categories on first use.
    fn lookup(&mut self, s: &str) -> Option<usize> {
        for (i, c) in self.scale.categories.iter().enumerate().skip(self.indexed) {
            self.index.entry(c.clone()).or_insert(i);
        }
        self.indexed = self.scale.categories.len();
        self.index.get(s).copied()
    }

    /// Maps a data value to a pixel coordinate.
    pub fn px(&self, v: f64) -> f32 {
        let mut t = if self.scale.kind == Kind::Ordinal {
            let n = self.scale.count() as f64;
            if self.on_band {
                (v - self.scale.extent[0] + 0.5) / n
            } else if n <= 1.0 {
                0.5
            } else {
                (v - self.scale.extent[0]) / (n - 1.0)
            }
        } else {
            self.scale.normalize(v)
        };
        if self.inverse {
            t = 1.0 - t;
        }
        self.span[0] + (t as f32) * (self.span[1] - self.span[0])
    }

    /// Maps a tick value (a power on log scales) to a pixel coordinate.
    fn tick_px(&self, t: f64) -> f32 {
        if self.scale.kind == Kind::Log {
            let mut n = self.scale.normalize_tick(t);
            if self.inverse {
                n = 1.0 - n;
            }
            self.span[0] + (n as f32) * (self.span[1] - self.span[0])
        } else {
            self.px(t)
        }
    }

    /// The width of one category band.
    pub fn band(&self) -> f32 {
        let n = if self.scale.kind == Kind::Ordinal {
            self.scale.count() as f32
        } else {
            1.0
        };
        let n = if self.on_band { n } else { (n - 1.0).max(1.0) };
        (self.span[1] - self.span[0]).abs() / n.max(1.0)
    }

    fn horizontal(&self) -> bool {
        self.dim == Dim::X
    }

    /// The value bars start from: 0, or the extent's end nearest it.
    fn start_value(&self) -> f64 {
        let [a, b] = self.scale.extent;
        if self.scale.kind == Kind::Log {
            return self.scale.base.powf(a);
        }
        if a > 0.0 {
            a
        } else if b < 0.0 {
            b
        } else {
            0.0
        }
    }

    fn label_style(&self, base: &TextStyle) -> TextStyle {
        base.with(self.opt.get("axisLabel"))
    }
}

/// A series laid out in a grid: data positions in data space.
struct Mapped {
    xa: usize,
    ya: usize,
    /// Whether the base (category) axis is y.
    horizontal: bool,
    /// x and y data values per item; NaN when missing.
    pts: Vec<[f64; 2]>,
    /// The stack start on the value axis per item; NaN without stacking.
    starts: Vec<f64>,
    /// Extra values on the value axis (candlestick, boxplot).
    extra: Vec<Vec<f64>>,
    /// The series index.
    index: usize,
    /// Whether a slider zoom may draw its shadow from the series.
    shadow: bool,
}

/// All grids of a chart.
pub struct Grids<'o> {
    rects: Vec<Rect>,
    opts: Vec<&'o Value>,
    xs: Vec<Axis<'o>>,
    ys: Vec<Axis<'o>>,
    mapped: HashMap<usize, Mapped>,
    /// Bar width and offset per series.
    bars: HashMap<usize, (f32, f32)>,
}

fn kind_of(opt: &Value) -> Kind {
    match opt.get("type").str() {
        Some("category") => Kind::Ordinal,
        Some("log") => Kind::Log,
        Some("time") => Kind::Time,
        _ => Kind::Interval,
    }
}

fn is_cartesian(s: &Series<'_>) -> bool {
    matches!(
        s.kind.as_str(),
        "line"
            | "bar"
            | "scatter"
            | "effectScatter"
            | "heatmap"
            | "candlestick"
            | "k"
            | "boxplot"
            | "pictorialBar"
    ) && matches!(
        s.opt.get("coordinateSystem").str(),
        None | Some("cartesian2d")
    )
}

impl<'o> Grids<'o> {
    pub fn build(ctx: &mut Ctx<'_, '_>, o: &'o Value, series: &[Series<'o>]) -> Grids<'o> {
        let opts: Vec<&Value> = o.get("grid").list().iter().collect();
        let mut g = Grids {
            rects: Vec::new(),
            opts,
            xs: Vec::new(),
            ys: Vec::new(),
            mapped: HashMap::new(),
            bars: HashMap::new(),
        };
        if !series.iter().any(is_cartesian) && o.get("xAxis").list().is_empty() {
            return g;
        }
        for (dim, key) in [(Dim::X, "xAxis"), (Dim::Y, "yAxis")] {
            let list = o.get(key).list();
            let mut used: HashMap<(usize, &str), usize> = HashMap::new();
            for opt in list {
                let grid = reference(opt, "gridIndex", "gridId", &g.opts);
                let kind = kind_of(opt);
                let categories: Vec<String> = opt
                    .get("data")
                    .items()
                    .iter()
                    .map(|c| c.text().or_else(|| c.get("value").text()).unwrap_or_default())
                    .collect();
                let collect = kind == Kind::Ordinal && categories.is_empty();
                let default = if dim == Dim::X {
                    ["bottom", "top"]
                } else {
                    ["left", "right"]
                };
                let position: &'static str = match opt.get("position").str() {
                    Some("top") => "top",
                    Some("bottom") => "bottom",
                    Some("left") => "left",
                    Some("right") => "right",
                    _ => {
                        let n = used.entry((grid, "n")).or_insert(0);
                        let p = default[(*n).min(1)];
                        *n += 1;
                        p
                    }
                };
                let axis = Axis {
                    opt,
                    dim,
                    grid,
                    position,
                    // The axis' kind from the start: reading the data depends on it.
                    scale: Scale {
                        kind,
                        ..Scale::ordinal(categories, 0)
                    },
                    on_band: kind == Kind::Ordinal && opt.get("boundaryGap").bool() != Some(false),
                    inverse: opt.get("inverse").truthy(),
                    span: [0.0, 0.0],
                    line_at: 0.0,
                    label_at: 0.0,
                    interval: 0,
                    show: opt.get("show").bool() != Some(false),
                    line_auto: false,
                    tick_auto: false,
                    labels: Vec::new(),
                    collect,
                    data: [f64::INFINITY, f64::NEG_INFINITY],
                    has_bars: false,
                    index: HashMap::new(),
                    indexed: 0,
                    window: None,
                };
                if dim == Dim::X {
                    g.xs.push(axis)
                } else {
                    g.ys.push(axis)
                }
            }
        }
        if g.xs.is_empty() || g.ys.is_empty() {
            return g;
        }
        let over = ctx.view.zoom.clone();
        let (targets, windows) = g.zoom_windows(o, &over);
        ctx.out.targets = targets;
        ctx.out.windows = windows;
        // Series the legend hides leave stacks and extents, as in ECharts.
        let view = ctx.view.clone();
        g.map_series(series, |s| view.hidden(o, &s.name));
        g.make_scales();
        for gi in 0..g.opts.len().max(1) {
            let opt = g.opts.get(gi).copied().unwrap_or(&Value::Null);
            let rect = layout::rect(opt, ctx.container("grid", gi), [0.0; 4]);
            g.rects.push(rect);
            g.layout_grid(ctx, gi, rect);
        }
        g.layout_bars(series);
        // Inside zooms act where their axis's grid is.
        for (zi, dz) in o.get("dataZoom").list().iter().enumerate() {
            if dz.get("type").str() != Some("inside") || dz.get("disabled").truthy() {
                continue;
            }
            let Some(&(dim, ai)) = ctx.out.targets.get(zi).and_then(|t| t.first()) else {
                continue;
            };
            let axis = if dim == Dim::X {
                g.xs.get(ai)
            } else {
                g.ys.get(ai)
            };
            if let Some(&r) = axis.and_then(|a| g.rects.get(a.grid)) {
                ctx.out.areas.push((r, zi, dim == Dim::Y));
            }
        }
        g
    }

    /// The tooltip header for value `v` of an axis: its category, date or number.
    pub(crate) fn axis_text(&self, dim: Dim, axis: usize, v: f64) -> String {
        let Some(a) = (if dim == Dim::X {
            self.xs.get(axis)
        } else {
            self.ys.get(axis)
        }) else {
            return String::new();
        };
        match a.scale.kind {
            Kind::Time => {
                let (y, mo, d) = time::civil(v);
                let in_day = v.rem_euclid(86_400_000.0);
                if in_day == 0.0 {
                    format!("{y}-{mo:02}-{d:02}")
                } else {
                    let s = (in_day / 1000.0) as i64;
                    format!(
                        "{y}-{mo:02}-{d:02} {:02}:{:02}:{:02}",
                        s / 3600,
                        s / 60 % 60,
                        s % 60
                    )
                }
            }
            _ => a.scale.label(v),
        }
    }

    /// Item `i`'s value on the value axis of series `series`, less its stack start.
    pub(crate) fn item_value(&self, series: usize, i: usize) -> Option<f64> {
        let m = self.mapped.get(&series)?;
        if !m.extra.get(i).is_none_or(Vec::is_empty) {
            return None;
        }
        let p = m.pts.get(i)?;
        let v = if m.horizontal { p[0] } else { p[1] };
        let start = m.starts.get(i).copied().unwrap_or(f64::NAN);
        Some(if start.is_nan() { v } else { v - start })
    }

    /// Records where series `s`'s items are, for tooltips; skipped for very large series.
    fn record_hits(
        &self,
        ctx: &mut Ctx<'_, '_>,
        o: &Value,
        s: &Series<'_>,
        m: &Mapped,
        rect: Rect,
    ) {
        if m.pts.len() > 20_000 {
            return;
        }
        let (xa, ya) = (&self.xs[m.xa], &self.ys[m.ya]);
        let (base_axis, value_axis) = if m.horizontal { (ya, xa) } else { (xa, ya) };
        let dim = if m.horizontal { Dim::Y } else { Dim::X };
        let axis = if m.horizontal { m.ya } else { m.xa };
        let band = base_axis.band();
        let by_data = s.opt.get("colorBy").str() == Some("data");
        let visual = super::visualmap::VisualMap::of(o, s.index);
        let size = symbol_size(
            s.opt.get("symbolSize"),
            if s.kind == "line" { 4.0 } else { 10.0 },
        );
        let (width, offset) = self.bars.get(&s.index).copied().unwrap_or((band * 0.6, -band * 0.3));
        let start = value_axis.px(value_axis.start_value());
        for (i, p) in m.pts.iter().enumerate() {
            if p[0].is_nan() || p[1].is_nan() {
                continue;
            }
            let (b, v) = if m.horizontal {
                (p[1], p[0])
            } else {
                (p[0], p[1])
            };
            let at = base_axis.px(b);
            if at < (if m.horizontal { rect.y } else { rect.x }) - 0.5
                || at
                    > (if m.horizontal {
                        rect.bottom()
                    } else {
                        rect.right()
                    }) + 0.5
            {
                continue;
            }
            let mut color = if by_data {
                data_color(o, s, i)
            } else {
                s.color.clone()
            }
            .color();
            if let Some(c) =
                s.data[i].item.and_then(|it| color_of(it.path(&["itemStyle", "color"])))
            {
                color = c;
            }
            if let Some(c) =
                visual.as_ref().and_then(|vm| vm.recolor(&s.data[i].cells, Some(color)))
            {
                color = c;
            }
            let shape = match s.kind.as_str() {
                "bar" | "pictorialBar" => {
                    let base_px = if m.starts[i].is_nan() {
                        start
                    } else {
                        value_axis.px(m.starts[i])
                    };
                    let len = value_axis.px(v) - base_px;
                    Shape::Rect(if m.horizontal {
                        Rect::new(base_px, at + offset, len, width)
                    } else {
                        Rect::new(at + offset, base_px, width, len)
                    })
                }
                "heatmap" => {
                    let (cx, cy) = (xa.px(p[0]), ya.px(p[1]));
                    let (w, h) = (xa.band(), ya.band());
                    Shape::Rect(Rect::new(cx - w / 2.0, cy - h / 2.0, w, h))
                }
                "candlestick" | "k" | "boxplot" => {
                    let vals = &m.extra[i];
                    let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
                    let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                    if !lo.is_finite() {
                        continue;
                    }
                    let (a, z) = (value_axis.px(lo), value_axis.px(hi));
                    let w = (band * 0.7).max(4.0);
                    Shape::Rect(if m.horizontal {
                        Rect::new(a.min(z), at - w / 2.0, (z - a).abs(), w)
                    } else {
                        Rect::new(at - w / 2.0, a.min(z), w, (z - a).abs())
                    })
                }
                _ => Shape::Circle(
                    (xa.px(p[0]), ya.px(p[1])),
                    (size.0.max(size.1) / 2.0).max(5.0),
                ),
            };
            if s.kind == "candlestick" || s.kind == "k" {
                let vals = &m.extra[i];
                let rising = vals.len() >= 2 && vals[1] >= vals[0];
                let is = s.opt.get("itemStyle");
                color = if rising {
                    color_of(is.get("color")).unwrap_or(Color::hex(0xeb5454))
                } else {
                    color_of(is.get("color0")).unwrap_or(Color::hex(0x47b262))
                };
            }
            ctx.out.hits.push(Hit {
                shape,
                series: s.index,
                index: i,
                color,
                spot: Some(Spot {
                    grid: base_axis.grid,
                    rect,
                    dim,
                    axis,
                    value: b,
                    at,
                    band,
                }),
                text: None,
            });
        }
    }

    /// The axes a data zoom controls: those it names, or else the first category axis, x
    /// before y, or else the first x axis.
    fn zoom_targets(&self, dz: &Value) -> Vec<(Dim, usize)> {
        let named: Vec<(Dim, usize)> = [("xAxisIndex", Dim::X), ("yAxisIndex", Dim::Y)]
            .into_iter()
            .flat_map(|(key, dim)| {
                dz.get(key)
                    .list()
                    .iter()
                    .filter_map(Value::num)
                    .map(move |i| (dim, i as usize))
                    .collect::<Vec<_>>()
            })
            .collect();
        if !named.is_empty() {
            return named;
        }
        let first = |axes: &[Axis<'_>]| axes.iter().position(|a| kind_of(a.opt) == Kind::Ordinal);
        match (first(&self.xs), first(&self.ys)) {
            (Some(i), _) => vec![(Dim::X, i)],
            (None, Some(i)) => vec![(Dim::Y, i)],
            _ if !self.xs.is_empty() => vec![(Dim::X, 0)],
            _ => Vec::new(),
        }
    }

    /// Reads the windows of data zooms: `startValue` and `endValue` as `getOption` resolves them,
    /// or the windows interaction set (`over`, in percent). Returns each zoom's axes and window
    /// in percent.
    fn zoom_windows(
        &mut self,
        o: &Value,
        over: &[Option<[f64; 2]>],
    ) -> (Vec<ZoomAxes>, Vec<[f64; 2]>) {
        let (mut targets, mut windows) = (Vec::new(), Vec::new());
        for (zi, dz) in o.get("dataZoom").list().iter().enumerate() {
            let axes_of = self.zoom_targets(dz);
            let pct = [
                dz.get("start").num().unwrap_or(0.0),
                dz.get("end").num().unwrap_or(100.0),
            ];
            let win = over.get(zi).copied().flatten();
            targets.push(axes_of.clone());
            windows.push(win.unwrap_or(pct));
            let (a, b) = (dz.get("startValue"), dz.get("endValue"));
            if win.is_none() && (a.is_null() || b.is_null()) {
                continue;
            }
            let filter = !matches!(dz.get("filterMode").str(), Some("none" | "empty"));
            for (dim, i) in axes_of {
                let axes = if dim == Dim::X {
                    &mut self.xs
                } else {
                    &mut self.ys
                };
                let Some(axis) = axes.get_mut(i) else {
                    continue;
                };
                let ordinal = axis.scale.kind == Kind::Ordinal;
                let n = axis.scale.categories.len();
                let mut lookup = |v: &Value| match v {
                    Value::String(s) => axis.lookup(s).map(|i| i as f64).or_else(|| time::parse(s)),
                    other => other.num(),
                };
                let (va, vb) = (lookup(a), lookup(b));
                let (lo, hi, [ps, pe]) = match win {
                    None => {
                        let (Some(lo), Some(hi)) = (va, vb) else {
                            continue;
                        };
                        (lo, hi, pct)
                    }
                    Some(w) => {
                        // Percent to value, as `AxisProxy` maps it over the data extent: the
                        // categories, or the line through the option's own two ends.
                        let map = |p: f64| -> Option<f64> {
                            if ordinal && n > 0 {
                                return Some((p / 100.0 * (n - 1) as f64).round());
                            }
                            let (v0, v1) = (va?, vb?);
                            if (pct[1] - pct[0]).abs() < 1e-9 {
                                return None;
                            }
                            let v = v0 + (p - pct[0]) / (pct[1] - pct[0]) * (v1 - v0);
                            Some(if ordinal { v.round() } else { v })
                        };
                        let (Some(lo), Some(hi)) = (map(w[0]), map(w[1])) else {
                            continue;
                        };
                        (lo, hi, w)
                    }
                };
                // A side at 0% or 100% leaves the axis's own extent there.
                let (lo, hi) = (lo.min(hi), lo.max(hi));
                let lo = if ps <= 0.0 { f64::NEG_INFINITY } else { lo };
                let hi = if pe >= 100.0 { f64::INFINITY } else { hi };
                axis.window = Some(([lo, hi], filter));
            }
        }
        (targets, windows)
    }

    /// Reads each cartesian series' data into data space, with stacking.
    fn map_series(&mut self, series: &[Series<'o>], hidden: impl Fn(&Series<'o>) -> bool) {
        let mut stacks: HashMap<(String, usize, usize), Vec<(f64, f64)>> = HashMap::new();
        for s in series.iter().filter(|s| is_cartesian(s) && !hidden(s)) {
            let xa = reference(
                s.opt,
                "xAxisIndex",
                "xAxisId",
                &self.xs.iter().map(|a| a.opt).collect::<Vec<_>>(),
            );
            let ya = reference(
                s.opt,
                "yAxisIndex",
                "yAxisId",
                &self.ys.iter().map(|a| a.opt).collect::<Vec<_>>(),
            );
            if xa >= self.xs.len() || ya >= self.ys.len() {
                continue;
            }
            let (xk, yk) = (self.xs[xa].scale.kind, self.ys[ya].scale.kind);
            // The base axis: category, then time, then x.
            let horizontal = if xk == Kind::Ordinal {
                false
            } else if yk == Kind::Ordinal {
                true
            } else {
                xk != Kind::Time && yk == Kind::Time
            };
            let kind = s.kind.as_str();
            let n = s.data.len();
            let mut pts = Vec::with_capacity(n);
            let mut extra = Vec::new();
            let dataset = !s.dims.is_empty();
            let enc_x = s.encode("x");
            let enc_y = s.encode("y");
            for (i, d) in s.data.iter().enumerate() {
                let (cx, cy): (Cell, Cell) = if matches!(kind, "candlestick" | "k" | "boxplot") {
                    // Items are the values only, unless they start with the category.
                    let vals: Vec<f64> = d.cells.iter().filter_map(Cell::num).collect();
                    let want = if kind == "boxplot" { 5 } else { 4 };
                    let (enc_base, enc_vals) = if horizontal {
                        (enc_y, s.encode_all("x"))
                    } else {
                        (enc_x, s.encode_all("y"))
                    };
                    let (base, vals) = if enc_vals.len() >= want {
                        let cell =
                            |c: usize| d.cells.get(c).and_then(Cell::num).unwrap_or(f64::NAN);
                        let base = enc_base
                            .and_then(|c| d.cells.get(c).cloned())
                            .unwrap_or(Cell::Num(i as f64));
                        (base, enc_vals.iter().take(want).map(|&c| cell(c)).collect())
                    } else if (if horizontal { yk } else { xk }) == Kind::Ordinal
                        && !matches!(d.cells.first(), Some(Cell::Str(_)))
                    {
                        // On a category axis ECharts puts the item's index before its values.
                        (
                            Cell::Num(i as f64),
                            vals.iter().copied().take(want).collect(),
                        )
                    } else if d.cells.len() > want {
                        (
                            d.cells[0].clone(),
                            vals[vals.len().saturating_sub(want)..].to_vec(),
                        )
                    } else {
                        (Cell::Num(i as f64), vals)
                    };
                    let mid = vals.iter().copied().fold(f64::NAN, f64::max);
                    extra.push(vals);
                    if horizontal {
                        (Cell::Num(mid), base)
                    } else {
                        (base, Cell::Num(mid))
                    }
                } else if d.scalar {
                    let v = d.cells.first().cloned().unwrap_or(Cell::None);
                    if horizontal {
                        (v, Cell::Num(i as f64))
                    } else {
                        (Cell::Num(i as f64), v)
                    }
                } else if dataset {
                    // With a category axis its column is the first and each series takes the
                    // next; without one each series takes the next two.
                    let (dx, dy) = if xk == Kind::Ordinal || yk == Kind::Ordinal {
                        let (base_col, val_col) = (0, s.ordinal + 1);
                        if horizontal {
                            (val_col, base_col)
                        } else {
                            (base_col, val_col)
                        }
                    } else {
                        (2 * s.ordinal, 2 * s.ordinal + 1)
                    };
                    let dx = enc_x.unwrap_or(dx);
                    let dy = enc_y.unwrap_or(dy);
                    (
                        d.cells.get(dx).cloned().unwrap_or(Cell::None),
                        d.cells.get(dy).cloned().unwrap_or(Cell::None),
                    )
                } else {
                    let dx = enc_x.unwrap_or(0);
                    let dy = enc_y.unwrap_or(1);
                    (
                        d.cells.get(dx).cloned().unwrap_or(Cell::None),
                        d.cells.get(dy).cloned().unwrap_or(Cell::None),
                    )
                };
                let x = decode(&mut self.xs[xa], &cx);
                let y = decode(&mut self.ys[ya], &cy);
                pts.push([x, y]);
            }
            // Stacking on the value axis, by item index, positives and negatives apart.
            let mut starts = vec![f64::NAN; n];
            if let Some(stack) = s.opt.get("stack").text().filter(|t| !t.is_empty()) {
                let strategy = s.opt.get("stackStrategy").str().unwrap_or("samesign");
                let key = (stack, xa, ya);
                let sums = stacks.entry(key).or_default();
                if sums.len() < n {
                    sums.resize(n, (0.0, 0.0));
                }
                let vi = usize::from(!horizontal);
                for (i, p) in pts.iter_mut().enumerate() {
                    let v = p[vi];
                    if v.is_nan() {
                        continue;
                    }
                    let (pos, neg) = &mut sums[i];
                    let target = if strategy == "all" || (strategy != "negative" && v >= 0.0) {
                        pos
                    } else {
                        neg
                    };
                    starts[i] = *target;
                    *target += v;
                    p[vi] = *target;
                }
            }
            let vi = usize::from(!horizontal);
            // A filtering zoom on the base axis leaves out what it hides from the value extent.
            let base_window = (if horizontal {
                &self.ys[ya]
            } else {
                &self.xs[xa]
            })
            .window
            .filter(|w| w.1)
            .map(|w| w.0);
            let inside =
                |p: &[f64; 2]| base_window.is_none_or(|w| p[1 - vi] >= w[0] && p[1 - vi] <= w[1]);
            let value_axis = if horizontal {
                &mut self.xs[xa]
            } else {
                &mut self.ys[ya]
            };
            if kind == "bar" || kind == "pictorialBar" {
                value_axis.has_bars = true;
            }
            for (i, p) in pts.iter().enumerate() {
                if inside(p) {
                    grow(&mut value_axis.data, p[vi]);
                    grow(&mut value_axis.data, starts[i]);
                }
            }
            for (vals, p) in extra.iter().zip(&pts) {
                if inside(p) {
                    for &v in vals {
                        grow(&mut value_axis.data, v);
                    }
                }
            }
            let base_axis = if horizontal {
                &mut self.ys[ya]
            } else {
                &mut self.xs[xa]
            };
            for p in &pts {
                grow(&mut base_axis.data, p[1 - vi]);
            }
            let shadow = matches!(kind, "line" | "bar" | "candlestick" | "scatter");
            self.mapped.insert(
                s.index,
                Mapped {
                    xa,
                    ya,
                    horizontal,
                    pts,
                    starts,
                    extra,
                    index: s.index,
                    shadow,
                },
            );
        }
    }

    fn make_scales(&mut self) {
        for axis in self.xs.iter_mut().chain(self.ys.iter_mut()) {
            let opt = axis.opt;
            let kind = kind_of(opt);
            if kind == Kind::Ordinal {
                let count = if axis.data[1].is_finite() {
                    axis.data[1].max(0.0) as usize + 1
                } else {
                    0
                };
                let cats = std::mem::take(&mut axis.scale.categories);
                axis.scale =
                    Scale::ordinal(cats, if axis.collect || count > 0 { count } else { 0 });
                if let Some(([a, b], _)) = axis.window {
                    let last = axis.scale.extent[1];
                    axis.scale.extent = [a.round().clamp(0.0, last), b.round().clamp(0.0, last)];
                }
                continue;
            }
            let [mut lo, mut hi] = axis.data;
            if !lo.is_finite() || !hi.is_finite() {
                (lo, hi) = (f64::NAN, f64::NAN);
            }
            let span = hi - lo;
            let gap = opt.get("boundaryGap");
            if kind != Kind::Log
                && let Value::Array(_) = gap
            {
                let total = if span.is_finite() { span } else { 0.0 };
                lo -= percent(gap.at(0), total).unwrap_or(0.0);
                hi += percent(gap.at(1), total).unwrap_or(0.0);
            }
            let fix = |v: &Value, data: f64| -> Option<f64> {
                match v {
                    Value::String(s) if s == "dataMin" || s == "dataMax" => Some(data),
                    Value::String(s) if kind == Kind::Time => time::parse(s),
                    other => other.num(),
                }
            };
            let min = fix(opt.get("min"), axis.data[0]);
            let max = fix(opt.get("max"), axis.data[1]);
            let mut fixed = [min.is_some(), max.is_some()];
            if let Some(m) = min {
                lo = m;
            }
            if let Some(m) = max {
                hi = m;
            }
            if let Some(([a, b], _)) = axis.window {
                if a.is_finite() {
                    (lo, fixed[0]) = (a, true);
                }
                if b.is_finite() {
                    (hi, fixed[1]) = (b, true);
                }
            }
            // Value axes include zero unless `scale: true`.
            if kind == Kind::Interval && !opt.get("scale").truthy() {
                if lo > 0.0 && hi > 0.0 && !fixed[0] {
                    lo = 0.0;
                }
                if lo < 0.0 && hi < 0.0 && !fixed[1] {
                    hi = 0.0;
                }
            }
            if lo.is_nan() || hi.is_nan() {
                (lo, hi) = (
                    if lo.is_nan() { 0.0 } else { lo },
                    if hi.is_nan() { 0.0 } else { hi },
                );
            }
            let nice = Nice {
                split: opt.get("splitNumber").num(),
                fixed,
                interval: opt.get("interval").num(),
                min_interval: opt.get("minInterval").num(),
                max_interval: opt.get("maxInterval").num(),
            };
            let base = opt.get("logBase").num().unwrap_or(10.0);
            axis.scale = Scale::numeric(kind, [lo, hi], base, nice);
        }
    }

    /// Lays out one grid: the rect, axis positions, labels and the outer-bounds shrink.
    fn layout_grid(&mut self, ctx: &mut Ctx<'_, '_>, gi: usize, raw: Rect) {
        let opt = self.opts.get(gi).copied().unwrap_or(&Value::Null);
        let mut rect = raw;
        self.place_axes(ctx, gi, rect);
        let contain_label = opt.get("containLabel").truthy();
        let mode = opt.get("outerBoundsMode").str().unwrap_or("auto");
        if contain_label {
            // The full bundle's legacy `containLabel`: each axis takes its labels' union size
            // plus the margin from the side it sits on.
            for dim in [Dim::X, Dim::Y] {
                let axes = if dim == Dim::X { &self.xs } else { &self.ys };
                for axis in axes.iter().filter(|a| a.grid == gi && a.show) {
                    if axis.opt.path(&["axisLabel", "inside"]).truthy() || axis.labels.is_empty() {
                        continue;
                    }
                    // Measured as `getTextRect` does: in the label's own font, `sans-serif`
                    // unless the label names one.
                    let st = axis.label_style(&ctx.base);
                    let own_font = !axis.opt.path(&["axisLabel", "fontFamily"]).is_null();
                    let (mut w, mut h) = (0.0f32, 0.0f32);
                    for l in &axis.labels {
                        let (lw, lh) = ctx.text_size(&l.text, &st);
                        let lw = if own_font {
                            lw
                        } else {
                            super::sans::width(&l.text, st.size)
                        };
                        // `rotateTextRect`: the turned label's upright size.
                        let (sin, cos) = (l.rotation.sin().abs(), l.rotation.cos().abs());
                        w = w.max(lw * cos + lh * sin);
                        h = h.max(lw * sin + lh * cos);
                    }
                    let margin =
                        axis.opt.path(&["axisLabel", "margin"]).num().unwrap_or(8.0) as f32;
                    if dim == Dim::X {
                        rect.h -= h + margin;
                        if axis.position == "top" {
                            rect.y += h + margin;
                        }
                    } else {
                        rect.w -= w + margin;
                        if axis.position == "left" {
                            rect.x += w + margin;
                        }
                    }
                }
            }
            self.rects[gi] = rect;
            self.place_axes(ctx, gi, rect);
            return;
        }
        let (outer, contain_all, clamp) = if mode == "same" || mode == "auto" {
            let outer = if mode == "same" {
                raw
            } else {
                let ob = opt.get("outerBounds");
                let ob = if ob.is_null() { &Value::Null } else { ob };
                let container = ctx.container("grid", gi);
                let mut r = layout::rect(ob, container, [0.0; 4]);
                if ob.is_null() {
                    r = container;
                }
                r
            };
            let contain = opt.get("outerBoundsContain").str() != Some("axisLabel");
            let cw = percent(opt.get("outerBoundsClampWidth"), f64::from(raw.w))
                .unwrap_or(f64::from(raw.w) * 0.25);
            let chh = percent(opt.get("outerBoundsClampHeight"), f64::from(raw.h))
                .unwrap_or(f64::from(raw.h) * 0.25);
            (Some(outer), contain, [cw as f32, chh as f32])
        } else {
            (None, false, [0.0, 0.0])
        };
        let Some(outer) = outer else { return };
        // Margins to shrink by: top, right, bottom, left.
        let mut margin = [0.0f32; 4];
        let fill = |r: Rect, horizontal: bool, proportion: f32, margin: &mut [f32; 4]| {
            let (o1, o2, lt, rb) = if horizontal {
                (outer.x - r.x, r.right() - outer.right(), 3, 1)
            } else {
                (outer.y - r.y, r.bottom() - outer.bottom(), 0, 2)
            };
            let apply = |o: f32, p: f32| {
                if o > 0.0 && !p.is_nan() && p > 1e-4 {
                    o / p
                } else {
                    o
                }
            };
            margin[lt] = margin[lt].max(apply(o1, 1.0 - proportion));
            margin[rb] = margin[rb].max(apply(o2, proportion));
        };
        for axis in self.xs.iter().chain(self.ys.iter()).filter(|a| a.grid == gi && a.show) {
            let horizontal = axis.horizontal();
            for l in axis.labels.iter().filter(|l| l.shown) {
                let mut p = (axis.tick_px(l.tick) - axis.span[0]) / (axis.span[1] - axis.span[0]);
                if !p.is_finite() {
                    p = f32::NAN;
                }
                // Proportions run left to right and top to bottom.
                let p = if horizontal { p } else { 1.0 - p };
                fill(l.rect, horizontal, p, &mut margin);
                fill(l.rect, !horizontal, f32::NAN, &mut margin);
            }
            if contain_all && let Some((r, center)) = name_rect(ctx, axis) {
                let p = if center { 0.5 } else { f32::NAN };
                fill(r, horizontal, p, &mut margin);
                fill(r, !horizontal, f32::NAN, &mut margin);
            }
        }
        fill(rect, true, f32::NAN, &mut margin);
        fill(rect, false, f32::NAN, &mut margin);
        if margin.iter().all(|&m| m <= 0.0) {
            return;
        }
        let shrink = |x: &mut f32, w: &mut f32, lt: f32, rb: f32, min: f32| {
            let (lt, rb) = (-lt.max(0.0), -rb.max(0.0));
            let old = *w;
            *w += lt + rb;
            let min = min.min(old).max(0.0);
            if *w < min {
                *w = min;
                *x += if lt >= 0.0 {
                    -lt
                } else if rb >= 0.0 {
                    old + rb
                } else if (lt + rb).abs() > 1e-8 {
                    (old - min) * lt / (lt + rb)
                } else {
                    0.0
                };
            } else {
                *x -= lt;
            }
        };
        shrink(&mut rect.x, &mut rect.w, margin[3], margin[1], clamp[0]);
        shrink(&mut rect.y, &mut rect.h, margin[0], margin[2], clamp[1]);
        self.rects[gi] = rect;
        self.place_axes(ctx, gi, rect);
    }

    /// Positions the axes of grid `gi` in `rect` and computes their labels.
    fn place_axes(&mut self, ctx: &mut Ctx<'_, '_>, gi: usize, rect: Rect) {
        for axis in self.xs.iter_mut().chain(self.ys.iter_mut()).filter(|a| a.grid == gi) {
            axis.span = if axis.dim == Dim::X {
                [rect.x, rect.right()]
            } else {
                [rect.bottom(), rect.y]
            };
        }
        // Axis lines and ticks show by default when the other axis is numeric.
        let numeric = |axes: &[Axis<'_>]| {
            axes.iter()
                .any(|a| a.grid == gi && matches!(a.scale.kind, Kind::Interval | Kind::Log))
        };
        let (x_numeric, y_numeric) = (numeric(&self.xs), numeric(&self.ys));
        for (axes, other_numeric) in [(&mut self.xs, y_numeric), (&mut self.ys, x_numeric)] {
            for a in axes.iter_mut().filter(|a| a.grid == gi) {
                a.line_auto = other_numeric;
                a.tick_auto = other_numeric && !(a.scale.kind == Kind::Ordinal && a.on_band);
            }
        }
        // On zero: the line moves to the other axis' zero when it is numeric and holds zero.
        let mut taken: Vec<(Dim, usize)> = Vec::new();
        for dim in [Dim::X, Dim::Y] {
            let count = if dim == Dim::X {
                self.xs.len()
            } else {
                self.ys.len()
            };
            for i in 0..count {
                let (axis, others) = if dim == Dim::X {
                    (&self.xs[i], &self.ys)
                } else {
                    (&self.ys[i], &self.xs)
                };
                if axis.grid != gi {
                    continue;
                }
                let offset = axis.opt.get("offset").num().unwrap_or(0.0) as f32;
                let bound = if dim == Dim::X {
                    [rect.y - offset, rect.bottom() + offset]
                } else {
                    [rect.x - offset, rect.right() + offset]
                };
                let raw = if matches!(axis.position, "top" | "left") {
                    bound[0]
                } else {
                    bound[1]
                };
                let on_zero_opt = axis.opt.path(&["axisLine", "onZero"]);
                let other_dim = if dim == Dim::X { Dim::Y } else { Dim::X };
                let mut zero = None;
                if on_zero_opt.truthy() {
                    let want =
                        axis.opt.path(&["axisLine", "onZeroAxisIndex"]).num().map(|v| v as usize);
                    for (j, o) in others.iter().enumerate() {
                        if o.grid != gi
                            || want.is_some_and(|w| w != j)
                            || taken.contains(&(other_dim, j))
                        {
                            continue;
                        }
                        let discouraged = on_zero_opt.str() == Some("auto") && o.has_bars && false;
                        if matches!(o.scale.kind, Kind::Interval | Kind::Log)
                            && o.scale.contains_zero()
                            && !discouraged
                        {
                            zero = Some(o.px(0.0).clamp(bound[0], bound[1]));
                            taken.push((dim, i));
                            break;
                        }
                    }
                }
                let axis = if dim == Dim::X {
                    &mut self.xs[i]
                } else {
                    &mut self.ys[i]
                };
                axis.line_at = zero.unwrap_or(raw);
                // ECharts 6 keeps labels and the name at the grid edge (`labelOffset`); only the
                // line and ticks move to zero.
                axis.label_at = raw;
            }
        }
        for axis in self.xs.iter_mut().chain(self.ys.iter_mut()).filter(|a| a.grid == gi) {
            make_labels(ctx, axis);
        }
    }

    /// Bar widths and offsets per base axis (`barGrid.js`).
    fn layout_bars(&mut self, series: &[Series<'o>]) {
        let mut groups: Vec<((bool, usize), Vec<&Series<'o>>)> = Vec::new();
        for s in series.iter().filter(|s| s.kind == "bar" || s.kind == "pictorialBar") {
            let Some(m) = self.mapped.get(&s.index) else {
                continue;
            };
            let key = (m.horizontal, if m.horizontal { m.ya } else { m.xa });
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, list)) => list.push(s),
                None => groups.push((key, vec![s])),
            }
        }
        for ((horizontal, ai), list) in groups {
            let axis = if horizontal {
                &self.ys[ai]
            } else {
                &self.xs[ai]
            };
            let band = if axis.scale.kind == Kind::Ordinal {
                axis.band()
            } else {
                // A value or time base axis: the smallest gap between data values.
                let mut vals: Vec<f64> = list
                    .iter()
                    .filter_map(|s| self.mapped.get(&s.index))
                    .flat_map(|m| m.pts.iter().map(move |p| p[usize::from(horizontal)]))
                    .filter(|v| v.is_finite())
                    .collect();
                vals.sort_by(f64::total_cmp);
                vals.dedup();
                let min_gap = vals.windows(2).map(|w| w[1] - w[0]).fold(f64::INFINITY, f64::min);
                let span = (axis.scale.extent[1] - axis.scale.extent[0]).abs();
                let len = (axis.span[1] - axis.span[0]).abs();
                if min_gap.is_finite() && span > 0.0 {
                    (min_gap / span) as f32 * len
                } else {
                    len / vals.len().max(1) as f32
                }
            }
            .max(1.0);
            struct Column {
                width: f32,
                max: f32,
                min: f32,
            }
            let mut stacks: Vec<(String, Column)> = Vec::new();
            let mut remained = band;
            let mut gap_opt: Option<Value> = None;
            let mut cat_gap_opt: Option<Value> = None;
            for (idx, s) in list.iter().enumerate() {
                if idx == 0 {
                    gap_opt = Some(s.opt.get("defaultBarGap").clone()).filter(|v| !v.is_null());
                }
                let id = s
                    .opt
                    .get("stack")
                    .text()
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| format!("__ec_stack_{}", s.index));
                let pos = match stacks.iter().position(|(k, _)| *k == id) {
                    Some(p) => p,
                    None => {
                        stacks.push((
                            id,
                            Column {
                                width: 0.0,
                                max: 0.0,
                                min: 0.0,
                            },
                        ));
                        stacks.len() - 1
                    }
                };
                let col = &mut stacks[pos].1;
                let bw = percent(s.opt.get("barWidth"), f64::from(band)).unwrap_or(0.0) as f32;
                if bw > 0.0 && col.width == 0.0 {
                    col.width = bw;
                    remained -= bw.min(remained);
                }
                if let Some(m) =
                    percent(s.opt.get("barMaxWidth"), f64::from(band)).filter(|&m| m > 0.0)
                {
                    col.max = m as f32;
                }
                let min = percent(s.opt.get("barMinWidth"), f64::from(band))
                    .filter(|&m| m > 0.0)
                    .unwrap_or(1.0);
                col.min = min as f32;
                if !s.opt.get("barGap").is_null() {
                    gap_opt = Some(s.opt.get("barGap").clone());
                }
                if !s.opt.get("barCategoryGap").is_null() {
                    cat_gap_opt = Some(s.opt.get("barCategoryGap").clone());
                }
            }
            let mut auto_count = stacks.len() as f32;
            let cat_gap = match cat_gap_opt {
                Some(v) => percent(&v, f64::from(band)).unwrap_or(0.0) as f32,
                None => ((35.0 - stacks.len() as f32 * 4.0).max(15.0)) / 100.0 * band,
            };
            let gap = gap_opt.as_ref().and_then(|v| percent(v, 1.0)).unwrap_or(0.0) as f32;
            let auto_width = |remained: f32, count: f32| {
                ((remained - cat_gap) / (count + (count - 1.0) * gap)).max(0.0)
            };
            let mut auto = auto_width(remained, auto_count);
            for (_, col) in stacks.iter_mut() {
                if col.width == 0.0 {
                    let mut w = auto;
                    if col.max > 0.0 && col.max < w {
                        w = col.max.min(remained);
                    }
                    if col.min > 0.0 && col.min > w {
                        w = col.min;
                    }
                    if w != auto {
                        col.width = w;
                        remained -= w + gap * w;
                        auto_count -= 1.0;
                    }
                } else {
                    let mut w = col.width;
                    if col.max > 0.0 {
                        w = w.min(col.max);
                    }
                    if col.min > 0.0 {
                        w = w.max(col.min);
                    }
                    col.width = w;
                    remained -= w + gap * w;
                    auto_count -= 1.0;
                }
            }
            auto = auto_width(remained, auto_count);
            let mut sum = 0.0;
            let mut last = 0.0;
            for (_, col) in stacks.iter_mut() {
                if col.width == 0.0 {
                    col.width = auto;
                }
                last = col.width;
                sum += col.width * (1.0 + gap);
            }
            sum -= last * gap;
            let mut offset = -sum / 2.0;
            let mut placed: HashMap<String, (f32, f32)> = HashMap::new();
            for (id, col) in &stacks {
                placed.insert(id.clone(), (col.width, offset));
                offset += col.width * (1.0 + gap);
            }
            for s in list {
                let id = s
                    .opt
                    .get("stack")
                    .text()
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| format!("__ec_stack_{}", s.index));
                if let Some(&p) = placed.get(&id) {
                    self.bars.insert(s.index, p);
                }
            }
        }
    }

    /// Paints horizontal slider data zooms: the box with a shadow of the first series, the
    /// window's filler and move bar, and the handles at its ends.
    pub fn paint_sliders(&self, ctx: &mut Ctx<'_, '_>, o: &Value) {
        for (zi, dz) in o.get("dataZoom").list().iter().enumerate() {
            let slider = match dz.get("type").str() {
                Some(t) => t == "slider",
                None => !dz.get("handleIcon").is_null(),
            };
            if !slider
                || dz.get("show").bool() == Some(false)
                || dz.get("orient").str() == Some("vertical")
            {
                continue;
            }
            let Some(&(Dim::X, ai)) = self.zoom_targets(dz).first() else {
                continue;
            };
            let Some(axis) = self.xs.get(ai) else {
                continue;
            };
            let grid = self.rects.get(axis.grid).copied().unwrap_or(ctx.rect);
            let rect = slider_rect(dz, grid, ctx.rect);
            // The handles keep a pixel inside the box.
            let (lo, hi) = (rect.x + 1.0, rect.right() - 1.0);
            let [ws, we] = ctx.out.windows.get(zi).copied().unwrap_or([
                dz.get("start").num().unwrap_or(0.0),
                dz.get("end").num().unwrap_or(100.0),
            ]);
            let pct = |p: f64| p.clamp(0.0, 100.0) as f32 / 100.0;
            let (x0, x1) = (lo + (hi - lo) * pct(ws), lo + (hi - lo) * pct(we));
            ctx.out.sliders.push(SliderSpot {
                zoom: zi,
                rect,
                lo,
                hi,
                x0,
                x1,
            });
            if let Some(bg) = Fill::of(dz.get("backgroundColor")) {
                ctx.fill_rect(rect, &bg);
            }
            if dz.get("showDataShadow").bool() != Some(false) {
                self.paint_shadow(ctx, dz, ai, rect, (x0, x1));
            }
            let filler = Fill::of(dz.get("fillerColor")).unwrap_or(Fill::Solid(Color {
                r: 135.0 / 255.0,
                g: 175.0 / 255.0,
                b: 1.0,
                a: 0.2,
            }));
            ctx.fill_rect(Rect::new(x0, rect.y, x1 - x0, rect.h), &filler);
            let move_size = dz.get("moveHandleSize").num().unwrap_or(7.0) as f32;
            let move_style = dz.get("moveHandleStyle");
            if move_size > 0.0 {
                let c = color_of(move_style.get("color")).unwrap_or(Color::hex(0x8292cc));
                let a = move_style.get("opacity").num().unwrap_or(0.5) as f32;
                ctx.fill_rect(
                    Rect::new(x0, rect.y - move_size, x1 - x0, move_size),
                    &Fill::Solid(Color { a: c.a * a, ..c }),
                );
            }
            let border = color_of(dz.get("borderColor")).unwrap_or(Color::hex(0xe0e4f2));
            ctx.stroke_rect(rect, &LineStyle::solid(border, 1.0));
            if move_size > 0.0 {
                let icon = dz.get("moveHandleIcon").str().unwrap_or("");
                let s = move_size;
                symbol::draw(
                    ctx,
                    icon,
                    ((x0 + x1) / 2.0, rect.y - s / 2.0),
                    (s, s),
                    &Fill::Solid(Color::hex(0xffffff)),
                    None,
                    0.0,
                );
            }
            let hs = dz.get("handleStyle");
            let fill = Fill::of(hs.get("color")).unwrap_or(Fill::Solid(Color::hex(0xffffff)));
            let line = LineStyle::solid(
                color_of(hs.get("borderColor")).unwrap_or(Color::hex(0xc0c9e6)),
                1.0,
            );
            let size = percent(dz.get("handleSize"), f64::from(rect.h)).unwrap_or(f64::from(rect.h))
                as f32;
            let icon = dz.get("handleIcon").str().unwrap_or("rect");
            for x in [x0, x1] {
                symbol::draw(
                    ctx,
                    icon,
                    (x, rect.y + rect.h / 2.0),
                    (size, size),
                    &fill,
                    Some(&line),
                    0.0,
                );
            }
        }
    }

    /// The shadow of the first line, bar, candlestick or scatter series on axis `ai`: its
    /// values by index across the box, brighter inside the window.
    fn paint_shadow(
        &self,
        ctx: &mut Ctx<'_, '_>,
        dz: &Value,
        ai: usize,
        rect: Rect,
        (x0, x1): (f32, f32),
    ) {
        let Some(m) = self
            .mapped
            .values()
            .filter(|m| m.xa == ai && !m.horizontal && m.shadow)
            .min_by_key(|m| m.index)
        else {
            return;
        };
        let vals: Vec<f64> = (0..m.pts.len())
            .map(|i| m.extra.get(i).and_then(|e| e.first().copied()).unwrap_or(m.pts[i][1]))
            .collect();
        let n = vals.len();
        if n < 2 {
            return;
        }
        let (mut vmin, mut vmax) = (f64::INFINITY, f64::NEG_INFINITY);
        for &v in vals.iter().filter(|v| v.is_finite()) {
            (vmin, vmax) = (vmin.min(v), vmax.max(v));
        }
        if !vmin.is_finite() {
            return;
        }
        let pad = (vmax - vmin) * 0.3;
        let (vmin, vmax) = (vmin - pad, vmax + pad);
        let bottom = rect.bottom();
        let y_of = |v: f64| {
            if vmax > vmin {
                bottom - ((v - vmin) / (vmax - vmin)) as f32 * rect.h
            } else {
                bottom
            }
        };
        let step = rect.w / (n - 1) as f32;
        let stride = ((n as f32 / rect.w).round() as usize).max(1);
        let mut line: Vec<(f32, f32)> = vec![(rect.x, bottom)];
        let mut last_empty = false;
        for (i, &v) in vals.iter().enumerate() {
            if i % stride != 0 {
                continue;
            }
            let x = rect.x + step * i as f32;
            let empty = !v.is_finite();
            if empty && !last_empty && i > 0 {
                let px = line.last().map_or(x, |p| p.0);
                line.push((px, bottom));
            } else if !empty && last_empty {
                line.push((x, bottom));
            }
            line.push((x, if empty { bottom } else { y_of(v) }));
            last_empty = empty;
        }
        line.push((rect.right(), bottom));
        let mut path = Path::new();
        path.move_to(line[0].0, line[0].1);
        for &(x, y) in &line[1..] {
            path.line_to(x, y);
        }
        path.close();
        for (key, inside, area_a, line_c) in [
            ("dataBackground", false, 0.2, 0xa1aed9),
            ("selectedDataBackground", true, 0.3, 0x8292cc),
        ] {
            let st = dz.get(key);
            let clip = if inside {
                Rect::new(x0, rect.y, x1 - x0, rect.h)
            } else {
                rect
            };
            let area = st.get("areaStyle");
            let c = color_of(area.get("color")).unwrap_or(Color::hex(0xc0c9e6));
            let a = area.get("opacity").num().unwrap_or(area_a) as f32;
            let fill = Fill::Solid(Color { a: c.a * a, ..c });
            let ls = LineStyle::of(st.get("lineStyle"), Color::hex(line_c), 0.5);
            if inside {
                ctx.fill_path(&path, &fill, clip);
                ctx.polyline(&line[1..line.len() - 1], &ls, clip);
            } else {
                // Outside the window: left and right of it.
                for part in [
                    Rect::new(rect.x, rect.y, x0 - rect.x, rect.h),
                    Rect::new(x1, rect.y, rect.right() - x1, rect.h),
                ] {
                    if part.w > 0.0 {
                        ctx.fill_path(&path, &fill, part);
                        ctx.polyline(&line[1..line.len() - 1], &ls, part);
                    }
                }
            }
        }
    }

    /// Paints split areas and split lines (`top == false`), or axis lines, ticks, labels and
    /// names (`top == true`).
    pub fn paint_axes(&self, ctx: &mut Ctx<'_, '_>, o: &Value, top: bool) {
        let base = ctx.base;
        for (gi, rect) in self.rects.iter().enumerate() {
            let gopt = self.opts.get(gi).copied().unwrap_or(&Value::Null);
            if !top && gopt.get("show").truthy() {
                if let Some(bg) = Fill::of(gopt.get("backgroundColor")) {
                    ctx.fill_rect(*rect, &bg);
                }
                let w = gopt.get("borderWidth").num().unwrap_or(1.0) as f32;
                let c = color_of(gopt.get("borderColor")).unwrap_or(Color::hex(0xcccccc));
                ctx.stroke_rect(*rect, &LineStyle::solid(c, w));
            }
        }
        for axis in self.xs.iter().chain(self.ys.iter()).filter(|a| a.show) {
            let Some(&rect) = self.rects.get(axis.grid) else {
                continue;
            };
            if top {
                paint_axis(ctx, axis, &base);
            } else {
                paint_split(ctx, axis, rect);
            }
        }
        let _ = o;
    }

    /// Paints a cartesian series.
    pub fn paint_series(
        &self,
        ctx: &mut Ctx<'_, '_>,
        o: &Value,
        s: &Series<'_>,
        all: &[Series<'_>],
    ) {
        let Some(m) = self.mapped.get(&s.index) else {
            return;
        };
        let (xa, ya) = (&self.xs[m.xa], &self.ys[m.ya]);
        let Some(&rect) = self.rects.get(xa.grid) else {
            return;
        };
        let clip_on = s.opt.get("clip").bool() != Some(false);
        let clip = if clip_on { rect } else { ctx.rect };
        match s.kind.as_str() {
            "bar" | "pictorialBar" => self.paint_bars(ctx, o, s, m, rect, clip),
            "line" => self.paint_line(ctx, o, s, m, clip, all),
            "scatter" | "effectScatter" => paint_scatter(ctx, o, s, m, xa, ya, clip),
            "heatmap" => paint_heatmap(ctx, o, s, m, xa, ya, clip),
            "candlestick" | "k" => paint_candles(ctx, s, m, xa, ya, clip),
            "boxplot" => paint_boxes(ctx, s, m, xa, ya, clip),
            _ => {}
        }
        self.record_hits(ctx, o, s, m, rect);
    }

    fn paint_bars(
        &self,
        ctx: &mut Ctx<'_, '_>,
        o: &Value,
        s: &Series<'_>,
        m: &Mapped,
        rect: Rect,
        clip: Rect,
    ) {
        let (xa, ya) = (&self.xs[m.xa], &self.ys[m.ya]);
        let (base_axis, value_axis) = if m.horizontal { (ya, xa) } else { (xa, ya) };
        let (width, offset) = self
            .bars
            .get(&s.index)
            .copied()
            .unwrap_or((base_axis.band() * 0.6, -base_axis.band() * 0.3));
        let start = value_axis.px(value_axis.start_value());
        let min_height = s.opt.get("barMinHeight").num().unwrap_or(0.0) as f32;
        let item_style = s.opt.get("itemStyle");
        let by_data = s.opt.get("colorBy").str() == Some("data");
        let show_bg = s.opt.get("showBackground").truthy();
        let bg = s.opt.get("backgroundStyle");
        let bg_fill = Fill::of(bg.get("color")).unwrap_or(Fill::Solid(Color {
            r: 180.0 / 255.0,
            g: 180.0 / 255.0,
            b: 180.0 / 255.0,
            a: 0.2,
        }));
        if is_large(s, 400.0) {
            // One path of rects in the series color.
            let mut cov = Coverage::new(clip, ctx.frame.scale());
            for (i, p) in m.pts.iter().enumerate() {
                let (b, v) = if m.horizontal {
                    (p[1], p[0])
                } else {
                    (p[0], p[1])
                };
                if b.is_nan() || v.is_nan() {
                    continue;
                }
                let lo = base_axis.px(b) + offset;
                let base_px = if m.starts[i].is_nan() {
                    start
                } else {
                    value_axis.px(m.starts[i])
                };
                let end = value_axis.px(v);
                if m.horizontal {
                    cov.rect(base_px, lo, end, lo + width);
                } else {
                    cov.rect(lo, base_px, lo + width, end);
                }
            }
            let opacity = item_style.get("opacity").num().unwrap_or(1.0) as f32;
            let c = s.color.color();
            cov.paint(
                ctx.frame,
                Color {
                    a: c.a * opacity,
                    ..c
                },
                clip,
            );
            return;
        }
        let label = s.opt.get("label");
        let visual = super::visualmap::VisualMap::of(o, s.index);
        let mut texts: Vec<PlacedText> = Vec::new();
        for (i, p) in m.pts.iter().enumerate() {
            let (b, v) = if m.horizontal {
                (p[1], p[0])
            } else {
                (p[0], p[1])
            };
            if b.is_nan() || v.is_nan() {
                continue;
            }
            let center = base_axis.px(b);
            let base_px = if m.starts[i].is_nan() {
                start
            } else {
                value_axis.px(m.starts[i])
            };
            let mut len = value_axis.px(v) - base_px;
            if len.abs() < min_height {
                len = if len <= 0.0 { -min_height } else { min_height };
            }
            let r = if m.horizontal {
                Rect::new(base_px, center + offset, len, width)
            } else {
                Rect::new(center + offset, base_px, width, len)
            };
            if show_bg {
                let bgr = if m.horizontal {
                    Rect::new(rect.x, center + offset, rect.w, width)
                } else {
                    Rect::new(center + offset, rect.y, width, rect.h)
                };
                ctx.fill_round_rect(bgr, radii(bg.get("borderRadius")), &bg_fill);
            }
            let item = s.data[i].item;
            let own = item.map(|it| it.get("itemStyle")).unwrap_or(&Value::Null);
            let mut fill = if by_data {
                data_color(o, s, i)
            } else {
                s.color.clone()
            };
            // The visual map colors items before their own styles do.
            if let Some(c) =
                visual.as_ref().and_then(|vm| vm.recolor(&s.data[i].cells, Some(fill.color())))
            {
                fill = Fill::Solid(c);
            }
            if let Some(f) = Fill::of(own.get("color")) {
                fill = f;
            }
            let opacity = own
                .get("opacity")
                .num()
                .or_else(|| item_style.get("opacity").num())
                .unwrap_or(1.0) as f32;
            let fill = fill.faded(opacity);
            let rad = if own.get("borderRadius").is_null() {
                radii(item_style.get("borderRadius"))
            } else {
                radii(own.get("borderRadius"))
            };
            let rr = super::draw::normalize(r).intersect(clip);
            // Corner radii follow the bar's direction: the far end is the "top".
            let rad = orient_radii(rad, m.horizontal, len < 0.0);
            ctx.fill_round_rect(rr, rad, &fill);
            let bw = own
                .get("borderWidth")
                .num()
                .or_else(|| item_style.get("borderWidth").num())
                .unwrap_or(0.0) as f32;
            if bw > 0.0 {
                let bc = color_of(own.get("borderColor"))
                    .or_else(|| color_of(item_style.get("borderColor")))
                    .unwrap_or(fill.color());
                ctx.stroke_rect(rr, &LineStyle::solid(bc, bw));
            }
            let lab = item.map(|it| it.get("label")).filter(|l| !l.is_null());
            let show = lab.and_then(|l| l.get("show").bool()).unwrap_or(label.get("show").truthy());
            if show {
                let raw = s.data[i].cells.first();
                let value = if s.data[i].scalar {
                    raw.and_then(Cell::num)
                } else {
                    Some(if m.starts[i].is_nan() {
                        v
                    } else {
                        v - m.starts[i]
                    })
                };
                let text = series_label(label, s, i, value);
                let pos = label.get("position").str().unwrap_or("inside");
                let dist = label.get("distance").num().unwrap_or(5.0) as f32;
                let rr = super::draw::normalize(r);
                let (at, al, va) = label_place(rr, pos, dist);
                let inside = pos.starts_with("inside") || pos == "inside";
                let color = label_color(label, &fill, inside);
                let st = TextStyle { color, ..ctx.base }.with(label);
                texts.push((text, at, al, va, st));
            }
        }
        for (t, at, al, va, st) in texts {
            ctx.text(&t, at, al, va, &st);
        }
    }

    fn paint_line(
        &self,
        ctx: &mut Ctx<'_, '_>,
        o: &Value,
        s: &Series<'_>,
        m: &Mapped,
        clip: Rect,
        _all: &[Series<'_>],
    ) {
        let (xa, ya) = (&self.xs[m.xa], &self.ys[m.ya]);
        // The visual maps color the line and its area along x or y, and each symbol.
        let visual = VisualMap::of(o, s.index);
        let gradient = visual.as_ref().and_then(|v| visual_gradient(ctx, v, s, xa, ya));
        let pts: Vec<(f32, f32)> = m
            .pts
            .iter()
            .map(|p| {
                if p[0].is_nan() || p[1].is_nan() {
                    (f32::NAN, f32::NAN)
                } else {
                    (xa.px(p[0]), ya.px(p[1]))
                }
            })
            .collect();
        let ls = s.opt.get("lineStyle");
        let line = LineStyle::of(ls, s.color.color(), 2.0);
        let smooth = match s.opt.get("smooth") {
            Value::Bool(true) => 0.5,
            Value::Number(n) => *n as f32,
            _ => 0.0,
        };
        let monotone = s.opt.get("smoothMonotone").str();
        let step = match s.opt.get("step") {
            Value::Bool(true) => Some("start"),
            Value::String(st) => Some(st.as_str()),
            _ => None,
        };
        let connect = s.opt.get("connectNulls").truthy();
        // Pieces between missing points.
        let mut segments: Vec<Vec<(f32, f32)>> = Vec::new();
        let mut cur = Vec::new();
        for &p in &pts {
            if p.0.is_nan() {
                if !connect && !cur.is_empty() {
                    segments.push(std::mem::take(&mut cur));
                }
                continue;
            }
            cur.push(p);
        }
        if !cur.is_empty() {
            segments.push(cur);
        }
        let horizontal = m.horizontal;
        if let Some(step) = step {
            segments =
                segments.into_iter().map(|seg| step_points(&seg, step, horizontal)).collect();
        }
        let value_axis = if horizontal { xa } else { ya };
        let area = s.opt.get("areaStyle");
        if !area.is_null() {
            let opacity = area.get("opacity").num().unwrap_or(0.7) as f32;
            let fill = Fill::of(area.get("color"))
                .or_else(|| gradient.clone())
                .unwrap_or_else(|| s.color.clone())
                .faded(opacity);
            let origin = match area.get("origin").str() {
                Some("start") => value_axis.px(if value_axis.inverse {
                    value_axis.scale.extent[1]
                } else {
                    value_axis.scale.extent[0]
                }),
                Some("end") => value_axis.px(if value_axis.inverse {
                    value_axis.scale.extent[0]
                } else {
                    value_axis.scale.extent[1]
                }),
                _ => value_axis.px(value_axis.start_value()),
            };
            let stacked = m.starts.iter().any(|v| !v.is_nan());
            let below: Vec<(f32, f32)> = m
                .pts
                .iter()
                .zip(&m.starts)
                .map(|(p, &st)| {
                    if p[0].is_nan() || p[1].is_nan() {
                        (f32::NAN, f32::NAN)
                    } else if horizontal {
                        (if st.is_nan() { origin } else { xa.px(st) }, ya.px(p[1]))
                    } else {
                        (xa.px(p[0]), if st.is_nan() { origin } else { ya.px(st) })
                    }
                })
                .filter(|p| !p.0.is_nan())
                .collect();
            let below = match step {
                Some(st) if stacked => step_points(&below, st, horizontal),
                _ => below,
            };
            let mut path = Path::new();
            for seg in &segments {
                if seg.len() < 2 && smooth == 0.0 && seg.len() < 2 {
                    continue;
                }
                curve(&mut path, seg, smooth, monotone);
                if stacked && below.len() == seg.len() {
                    let rev: Vec<(f32, f32)> = below.iter().rev().copied().collect();
                    let (x, y) = rev[0];
                    path.line_to(x, y);
                    curve_continue(&mut path, &rev, smooth, monotone);
                } else {
                    let (first, last) = (seg[0], seg[seg.len() - 1]);
                    if horizontal {
                        path.line_to(origin, last.1);
                        path.line_to(origin, first.1);
                    } else {
                        path.line_to(last.0, origin);
                        path.line_to(first.0, origin);
                    }
                }
                path.close();
            }
            ctx.fill_path(&path, &fill, clip);
        }
        if line.width > 0.0 && ls.get("width").num() != Some(0.0) {
            // One path of every piece, as ECharts' polyline.
            let mut path = Path::new();
            for seg in segments.iter().filter(|seg| seg.len() >= 2) {
                if smooth > 0.0 {
                    curve(&mut path, seg, smooth, monotone);
                } else {
                    path.move_to(seg[0].0, seg[0].1);
                    for &(x, y) in &seg[1..] {
                        path.line_to(x, y);
                    }
                }
            }
            match Fill::of(ls.get("color")).or_else(|| gradient.clone()) {
                Some(Fill::Solid(color)) => {
                    ctx.stroke_path(
                        &path,
                        &LineStyle {
                            color,
                            ..line.clone()
                        },
                        clip,
                    );
                }
                Some(fill @ (Fill::Linear { .. } | Fill::Radial { .. })) => {
                    // zrender lays a stroke's gradient over its bounds widened by the line, at
                    // least 4 pixels when nothing is filled.
                    if let Some(b) = path.bounds() {
                        let w = line.width.max(4.0);
                        let b = Rect::new(b.x - w / 2.0, b.y - w / 2.0, b.w + w, b.h + w);
                        ctx.stroke_path_with(&path, &line, &fill, b, clip);
                    }
                }
                _ => ctx.stroke_path(&path, &line, clip),
            }
        }
        // Symbols.
        if s.opt.get("showSymbol").bool() == Some(false) {
            return;
        }
        let kind = s.opt.get("symbol").str().unwrap_or("emptyCircle");
        let size = symbol_size(s.opt.get("symbolSize"), 4.0);
        let base_axis = if horizontal { ya } else { xa };
        let shown = symbols_shown(s, base_axis, size, pts.len());
        let item_style = s.opt.get("itemStyle");
        let border = LineStyle::of(
            &Value::Null,
            s.color.color(),
            item_style.get("borderWidth").num().unwrap_or(0.0) as f32,
        );
        let label = s.opt.get("label");
        let show_label = label.get("show").truthy();
        for (i, &p) in pts.iter().enumerate() {
            if p.0.is_nan() || !shown(i, m.pts[i][usize::from(horizontal)]) {
                continue;
            }
            if !clip.contains(p.0, p.1) && clip != ctx.rect {
                // ECharts hides symbols outside the clip.
                if p.0 < clip.x - 0.5
                    || p.0 > clip.right() + 0.5
                    || p.1 < clip.y - 0.5
                    || p.1 > clip.bottom() + 0.5
                {
                    continue;
                }
            }
            let item = s.data[i].item;
            let own_kind = item.and_then(|it| it.get("symbol").str()).unwrap_or(kind);
            let own_size = item
                .map(|it| it.get("symbolSize"))
                .filter(|v| !v.is_null())
                .map_or(size, |v| symbol_size(v, size.0));
            let own = item.and_then(|it| Fill::of(it.path(&["itemStyle", "color"])));
            let mapped =
                visual.as_ref().and_then(|v| v.recolor(&s.data[i].cells, Some(s.color.color())));
            let fill = own.or(mapped.map(Fill::Solid)).unwrap_or_else(|| s.color.clone());
            let opacity = item_style.get("opacity").num().unwrap_or(1.0) as f32;
            symbol::draw(
                ctx,
                own_kind,
                p,
                own_size,
                &fill.faded(opacity),
                Some(&border),
                0.0,
            );
        }
        if show_label {
            let pos = label.get("position").str().unwrap_or("top");
            let dist = label.get("distance").num().unwrap_or(5.0) as f32;
            let inside = pos.starts_with("inside");
            let st = TextStyle {
                color: label_color(label, &s.color, inside),
                ..ctx.base
            }
            .with(label);
            for (i, &p) in pts.iter().enumerate() {
                if p.0.is_nan() {
                    continue;
                }
                let v = m.pts[i][usize::from(!horizontal)]
                    - if m.starts[i].is_nan() {
                        0.0
                    } else {
                        m.starts[i]
                    };
                let text = series_label(label, s, i, Some(v));
                let r = Rect::new(p.0 - size.0 / 2.0, p.1 - size.1 / 2.0, size.0, size.1);
                let (at, al, va) = label_place(r, pos, dist);
                ctx.text(&text, at, al, va, &st);
            }
        }
    }
}

/// The corner radii of a bar: options give top left, top right, bottom right, bottom left of
/// an upward bar.
fn orient_radii(r: [f32; 4], horizontal: bool, negative: bool) -> [f32; 4] {
    let _ = (horizontal, negative);
    r
}

fn grow(e: &mut [f64; 2], v: f64) {
    if v.is_finite() {
        e[0] = e[0].min(v);
        e[1] = e[1].max(v);
    }
}

/// A cell's value on `axis`: a category index, timestamp or number.
fn decode(axis: &mut Axis<'_>, c: &Cell) -> f64 {
    match (axis.scale.kind, c) {
        (Kind::Ordinal, Cell::Num(n)) => *n,
        (Kind::Ordinal, Cell::Str(s)) => match axis.lookup(s) {
            Some(i) => i as f64,
            None if axis.collect => {
                axis.scale.categories.push(s.clone());
                (axis.scale.categories.len() - 1) as f64
            }
            None => f64::NAN,
        },
        (Kind::Time, Cell::Str(s)) => time::parse(s).unwrap_or(f64::NAN),
        (_, Cell::Num(n)) => *n,
        _ => f64::NAN,
    }
}

/// Computes an axis' labels: values, texts, boxes and which show.
fn make_labels(ctx: &mut Ctx<'_, '_>, axis: &mut Axis<'_>) {
    axis.labels.clear();
    let label_opt = axis.opt.get("axisLabel");
    let st = axis.label_style(&ctx.base);
    let margin = label_opt.get("margin").num().unwrap_or(8.0) as f32;
    let inside = label_opt.get("inside").truthy();
    let dir = match axis.position {
        "top" | "left" => -1.0,
        _ => 1.0,
    } * if inside { -1.0 } else { 1.0 };
    let formatter = label_opt.get("formatter");
    let mut ticks: Vec<(f64, bool)> = Vec::new();
    if axis.scale.kind == Kind::Ordinal {
        let n = axis.scale.count();
        let interval = match label_opt.get("interval") {
            Value::Number(v) => *v as usize,
            _ => category_interval(ctx, axis, &st),
        };
        axis.interval = interval;
        // `ordinalScaleCreateTicks`: from the first category, or the first multiple of the step
        // when zoomed in; the ends are always ticks, off the interval when not on it.
        let step = interval + 1;
        let (first, last) = (axis.scale.extent[0] as usize, axis.scale.extent[1] as usize);
        let mut start = first;
        if first != 0 && step > 1 && n / step > 2 {
            start = first.div_ceil(step) * step;
        }
        if n > 0 && start != first {
            ticks.push((first as f64, true));
        }
        let mut t = start;
        while t <= last && n > 0 {
            ticks.push((t as f64, false));
            t += step;
        }
        if n > 0 && t - step != last {
            ticks.push((last as f64, true));
        }
    } else {
        ticks = axis.scale.ticks.iter().map(|&t| (t, false)).collect();
    }
    if !label_opt.get("show").bool().unwrap_or(true) {
        return;
    }
    // `buildAxisLabel`: a label turns `rotate` degrees on screen, aligned for the turn
    // unless the options align it.
    let rotation = (label_opt.get("rotate").num().unwrap_or(0.0) as f32).to_radians();
    let axis_rotation = if axis.horizontal() { 0.0 } else { FRAC_PI_2 };
    let (_, align, valign) = inner_text_layout(axis_rotation, rotation, dir);
    let align = Align::of(label_opt.get("align")).unwrap_or(align);
    let valign = VAlign::of(label_opt.get("verticalAlign"))
        .or_else(|| VAlign::of(label_opt.get("baseline")))
        .unwrap_or(valign);
    let ends = [
        (
            Align::of(label_opt.get("alignMinLabel")).unwrap_or(align),
            VAlign::of(label_opt.get("verticalAlignMinLabel")).unwrap_or(valign),
        ),
        (
            Align::of(label_opt.get("alignMaxLabel")).unwrap_or(align),
            VAlign::of(label_opt.get("verticalAlignMaxLabel")).unwrap_or(valign),
        ),
    ];
    let count = ticks.len();
    for (i, (t, off)) in ticks.into_iter().enumerate() {
        let raw = axis.scale.label(t);
        let text = format_label(formatter, &raw, t, axis);
        let (w, h) = ctx.text_size(&text, &st);
        let pos = axis.tick_px(t);
        let at = if axis.horizontal() {
            (pos, axis.label_at + dir * margin)
        } else {
            (axis.label_at + dir * margin, pos)
        };
        let (align, valign) = match i {
            0 => ends[0],
            i if i + 1 == count => ends[1],
            _ => (align, valign),
        };
        axis.labels.push(Label {
            tick: t,
            text,
            rect: turned_box(at, w, h, align, valign, rotation),
            at,
            align,
            valign,
            rotation,
            size: (w, h),
            shown: true,
            off_interval: off,
        });
    }
    // Ends: off-interval category labels hide; otherwise the outermost label hides when it
    // overlaps its neighbor. A category axis with `interval: 0` shows every label.
    if axis.scale.kind == Kind::Ordinal && label_opt.get("interval").num() == Some(0.0) {
        return;
    }
    let n = axis.labels.len();
    for (opt_key, outer, inner) in [
        ("showMinLabel", 0usize, 1usize),
        ("showMaxLabel", n.wrapping_sub(1), n.wrapping_sub(2)),
    ] {
        if n < 2 {
            break;
        }
        let o = label_opt.get(opt_key);
        if o.is_null() && axis.labels[outer].off_interval {
            axis.labels[outer].shown = false;
            continue;
        }
        if o.bool() == Some(false) {
            axis.labels[outer].shown = false;
            continue;
        }
        if axis.labels[outer].intersects(&axis.labels[inner], 0.1) {
            if o.bool() == Some(true) {
                axis.labels[inner].shown = false;
            } else {
                axis.labels[outer].shown = false;
            }
        }
    }
}

/// `calculateCategoryInterval`: how many labels to skip so they do not overlap.
fn category_interval(ctx: &mut Ctx<'_, '_>, axis: &Axis<'_>, st: &TextStyle) -> usize {
    let n = axis.scale.count();
    if n < 2 {
        return 0;
    }
    let rotate = axis.opt.path(&["axisLabel", "rotate"]).num().unwrap_or(0.0) as f32;
    let axis_rotate = if axis.horizontal() { 0.0 } else { 90.0 };
    let rotation = (axis_rotate - rotate).to_radians();
    let step = if n > 40 { (n / 40).max(1) } else { 1 };
    let unit = axis.px(1.0) - axis.px(0.0);
    let unit_w = (unit * rotation.cos()).abs();
    let unit_h = (unit * rotation.sin()).abs();
    let (mut max_w, mut max_h) = (0.0f32, 0.0f32);
    let formatter = axis.opt.path(&["axisLabel", "formatter"]);
    let mut t = axis.scale.extent[0] as usize;
    while t <= axis.scale.extent[1] as usize {
        let raw = axis.scale.label(t as f64);
        let text = format_label(formatter, &raw, t as f64, axis);
        let (w, h) = ctx.text_size(&text, st);
        max_w = max_w.max(w * 1.3).max(7.0);
        max_h = max_h.max(h * 1.3).max(7.0);
        t += step;
    }
    let dw = if unit_w == 0.0 {
        f32::INFINITY
    } else {
        max_w / unit_w
    };
    let dh = if unit_h == 0.0 {
        f32::INFINITY
    } else {
        max_h / unit_h
    };
    let v = dw.min(dh).floor();
    if v.is_finite() {
        v.max(0.0) as usize
    } else {
        0
    }
}

/// Applies an `axisLabel.formatter` string template.
fn format_label(formatter: &Value, raw: &str, t: f64, axis: &Axis<'_>) -> String {
    match formatter.str() {
        Some(f) if axis.scale.kind == Kind::Time => time_template(f, t),
        Some(f) => f.replace("{value}", raw),
        None => raw.to_string(),
    }
}

/// `ECharts`' time templates: `{yyyy}`, `{MM}`, `{dd}`, `{HH}`, `{mm}`, `{ss}`, `{MMM}`, `{d}`.
fn time_template(f: &str, t: f64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (y, mo, d) = time::civil(t);
    let day = t.rem_euclid(86_400_000.0);
    let (h, mi, s) = (
        (day / 3_600_000.0) as i64,
        (day % 3_600_000.0 / 60_000.0) as i64,
        (day % 60_000.0 / 1000.0) as i64,
    );
    f.replace("{yyyy}", &y.to_string())
        .replace("{yy}", &format!("{:02}", y % 100))
        .replace("{MMMM}", MONTHS[(mo - 1) as usize])
        .replace("{MMM}", MONTHS[(mo - 1) as usize])
        .replace("{MM}", &format!("{mo:02}"))
        .replace("{M}", &mo.to_string())
        .replace("{dd}", &format!("{d:02}"))
        .replace("{d}", &d.to_string())
        .replace("{HH}", &format!("{h:02}"))
        .replace("{H}", &h.to_string())
        .replace("{mm}", &format!("{mi:02}"))
        .replace("{m}", &mi.to_string())
        .replace("{ss}", &format!("{s:02}"))
        .replace("{s}", &s.to_string())
}

/// The box of an axis name and whether it is centered on the axis.
fn name_rect(ctx: &mut Ctx<'_, '_>, axis: &Axis<'_>) -> Option<(Rect, bool)> {
    let (text, at, al, va, st, center) = name_layout(ctx, axis)?;
    let (w, h) = ctx.text_size(&text, &st);
    let x = match al {
        Align::Left => at.0,
        Align::Center => at.0 - w / 2.0,
        Align::Right => at.0 - w,
    };
    let y = match va {
        VAlign::Top => at.1,
        VAlign::Middle => at.1 - h / 2.0,
        VAlign::Bottom => at.1 - h,
    };
    Some((Rect::new(x, y, w, h), center))
}

#[allow(clippy::type_complexity)]
fn name_layout(
    ctx: &mut Ctx<'_, '_>,
    axis: &Axis<'_>,
) -> Option<(String, (f32, f32), Align, VAlign, TextStyle, bool)> {
    let name = axis.opt.get("name").text().filter(|n| !n.is_empty())?;
    let loc = axis.opt.get("nameLocation").str().unwrap_or("end");
    let gap = axis.opt.get("nameGap").num().unwrap_or(15.0) as f32;
    let st = ctx.base.with(axis.opt.get("nameTextStyle"));
    let dir = if matches!(axis.position, "top" | "left") {
        -1.0
    } else {
        1.0
    };
    let (s0, s1) = (axis.span[0], axis.span[1]);
    let (lo, hi) = if axis.inverse { (s1, s0) } else { (s0, s1) };
    let horizontal = axis.horizontal();
    Some(match (loc, horizontal) {
        ("end", true) => (
            name,
            (hi + gap, axis.line_at),
            Align::Left,
            VAlign::Middle,
            st,
            false,
        ),
        ("start", true) => (
            name,
            (lo - gap, axis.line_at),
            Align::Right,
            VAlign::Middle,
            st,
            false,
        ),
        ("end", false) => (
            name,
            (axis.line_at, hi - gap),
            Align::Center,
            VAlign::Bottom,
            st,
            false,
        ),
        ("start", false) => (
            name,
            (axis.line_at, lo + gap),
            Align::Center,
            VAlign::Top,
            st,
            false,
        ),
        (_, true) => {
            let y = axis.label_at + dir * gap;
            (
                name,
                ((s0 + s1) / 2.0, y),
                Align::Center,
                if dir > 0.0 {
                    VAlign::Top
                } else {
                    VAlign::Bottom
                },
                st,
                true,
            )
        }
        (_, false) => {
            // Rotated in ECharts; drawn level here, centered on its spot.
            let x = axis.label_at + dir * gap;
            (
                name,
                (x, (s0 + s1) / 2.0),
                if dir > 0.0 { Align::Left } else { Align::Right },
                VAlign::Middle,
                st,
                true,
            )
        }
    })
}

/// Pixel coordinates of an axis' ticks (band edges on a category axis with boundary gaps).
fn tick_coords(axis: &Axis<'_>, interval: usize) -> Vec<(f32, f64)> {
    if axis.scale.kind == Kind::Ordinal {
        let (first, last) = (axis.scale.extent[0] as usize, axis.scale.extent[1] as usize);
        let align = axis.opt.path(&["axisTick", "alignWithLabel"]).truthy();
        let step = interval + 1;
        let mut out = Vec::new();
        if axis.on_band && !align {
            let half = axis.band() / 2.0 * if axis.inverse { -1.0 } else { 1.0 };
            let sign = if axis.span[1] >= axis.span[0] {
                1.0
            } else {
                -1.0
            };
            let mut t = first;
            while t <= last {
                out.push((axis.px(t as f64) - half * sign, t as f64));
                t += step;
            }
            out.push((axis.px(last as f64) + half * sign, (last + 1) as f64));
        } else {
            let mut t = first;
            while t <= last {
                out.push((axis.px(t as f64), t as f64));
                t += step;
            }
            if (last - first) % step != 0 {
                out.push((axis.px(last as f64), last as f64));
            }
        }
        out
    } else {
        axis.scale.ticks.iter().map(|&t| (axis.tick_px(t), t)).collect()
    }
}

fn tick_interval(axis: &Axis<'_>, key: &str) -> usize {
    match axis.opt.path(&[key, "interval"]) {
        Value::Number(n) => *n as usize,
        _ => axis.interval,
    }
}

fn paint_split(ctx: &mut Ctx<'_, '_>, axis: &Axis<'_>, rect: Rect) {
    let horizontal = axis.horizontal();
    let area = axis.opt.get("splitArea");
    if area.get("show").truthy() {
        let coords = tick_coords(axis, tick_interval(axis, "splitArea"));
        let colors: Vec<Fill> =
            area.path(&["areaStyle", "color"]).list().iter().filter_map(Fill::of).collect();
        if !colors.is_empty() {
            for (i, w) in coords.windows(2).enumerate() {
                let (a, b) = (w[0].0, w[1].0);
                let r = if horizontal {
                    Rect::new(a.min(b), rect.y, (b - a).abs(), rect.h)
                } else {
                    Rect::new(rect.x, a.min(b), rect.w, (b - a).abs())
                };
                ctx.fill_rect(r, &colors[i % colors.len()]);
            }
        }
    }
    let split = axis.opt.get("splitLine");
    if !split.get("show").truthy() {
        return;
    }
    let ls = split.get("lineStyle");
    let colors: Vec<Color> = ls.get("color").list().iter().filter_map(color_of).collect();
    let width = ls.get("width").num().unwrap_or(1.0) as f32;
    let coords = tick_coords(axis, tick_interval(axis, "splitLine"));
    let show_min = split.get("showMinLine").bool() != Some(false);
    let show_max = split.get("showMaxLine").bool() != Some(false);
    let n = coords.len();
    for (i, &(c, _)) in coords.iter().enumerate() {
        if (i == 0 && !show_min) || (i + 1 == n && !show_max) {
            continue;
        }
        let color = colors.get(i % colors.len().max(1)).copied().unwrap_or(Color::hex(0xdbdee4));
        let style = LineStyle {
            dash: super::draw::dash(ls.get("type"), width),
            opacity: ls.get("opacity").num().unwrap_or(1.0) as f32,
            ..LineStyle::solid(color, width)
        };
        let c = crisp(c, width, true);
        if horizontal {
            ctx.line((c, rect.y), (c, rect.bottom()), &style, ctx.rect);
        } else {
            ctx.line((rect.x, c), (rect.right(), c), &style, ctx.rect);
        }
    }
}

fn paint_axis(ctx: &mut Ctx<'_, '_>, axis: &Axis<'_>, base: &TextStyle) {
    let horizontal = axis.horizontal();
    let dir = if matches!(axis.position, "top" | "left") {
        -1.0
    } else {
        1.0
    };
    let line_opt = axis.opt.get("axisLine");
    let show_line = match line_opt.get("show") {
        Value::String(s) if s == "auto" => axis.line_auto,
        v => v.truthy(),
    };
    if show_line {
        let ls = LineStyle::of(line_opt.get("lineStyle"), Color::hex(0x54555a), 1.0);
        let at = crisp(axis.line_at, ls.width, true);
        let (a, b) = (axis.span[0], axis.span[1]);
        if horizontal {
            ctx.line((a.min(b), at), (a.max(b), at), &ls, ctx.rect);
        } else {
            ctx.line((at, a.min(b)), (at, a.max(b)), &ls, ctx.rect);
        }
    }
    let tick_opt = axis.opt.get("axisTick");
    let show_tick = match tick_opt.get("show") {
        Value::String(s) if s == "auto" => axis.tick_auto,
        v => v.truthy(),
    };
    if show_tick {
        let ls = LineStyle::of(
            tick_opt.get("lineStyle"),
            color_of(line_opt.path(&["lineStyle", "color"])).unwrap_or(Color::hex(0x54555a)),
            1.0,
        );
        let len = tick_opt.get("length").num().unwrap_or(5.0) as f32;
        let tdir = dir
            * if tick_opt.get("inside").truthy() {
                -1.0
            } else {
                1.0
            };
        let hidden: Vec<f64> = axis.labels.iter().filter(|l| !l.shown).map(|l| l.tick).collect();
        for (c, t) in tick_coords(axis, tick_interval(axis, "axisTick")) {
            if axis.scale.kind != Kind::Ordinal && hidden.contains(&t) {
                continue;
            }
            let c = crisp(c, ls.width, true);
            if horizontal {
                ctx.line(
                    (c, axis.line_at),
                    (c, axis.line_at + tdir * len),
                    &ls,
                    ctx.rect,
                );
            } else {
                ctx.line(
                    (axis.line_at, c),
                    (axis.line_at + tdir * len, c),
                    &ls,
                    ctx.rect,
                );
            }
        }
    }
    let st = axis.label_style(base);
    for l in axis.labels.iter().filter(|l| l.shown) {
        ctx.text_turned(&l.text, l.at, l.align, l.valign, &st, l.rotation);
    }
    if let Some((text, at, al, va, st, _)) = name_layout(ctx, axis) {
        ctx.text(&text, at, al, va, &st);
    }
}

/// Points of a stepped line.
fn step_points(seg: &[(f32, f32)], step: &str, horizontal: bool) -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(seg.len() * 2);
    for (i, &p) in seg.iter().enumerate() {
        if i == 0 {
            out.push(p);
            continue;
        }
        let q = seg[i - 1];
        if horizontal {
            match step {
                "end" => out.push((q.0, p.1)),
                "middle" => {
                    let my = (q.1 + p.1) / 2.0;
                    out.push((q.0, my));
                    out.push((p.0, my));
                }
                _ => out.push((p.0, q.1)),
            }
        } else {
            match step {
                "end" => out.push((q.0, p.1)),
                "middle" => {
                    let mx = (q.0 + p.0) / 2.0;
                    out.push((mx, q.1));
                    out.push((mx, p.1));
                }
                _ => out.push((p.0, q.1)),
            }
        }
        out.push(p);
    }
    out
}

/// Adds a polyline or `ECharts`' smoothed curve through `pts` (`poly.js` `drawSegment`).
fn curve(path: &mut Path, pts: &[(f32, f32)], smooth: f32, monotone: Option<&str>) {
    let Some(&(x, y)) = pts.first() else { return };
    path.move_to(x, y);
    curve_continue(path, pts, smooth, monotone);
}

fn curve_continue(path: &mut Path, pts: &[(f32, f32)], smooth: f32, monotone: Option<&str>) {
    let n = pts.len();
    let (mut px, mut py) = pts[0];
    let (mut cp0x, mut cp0y) = pts[0];
    let mut i = 1;
    while i < n {
        let (x, y) = pts[i];
        let (dx, dy) = (x - px, y - py);
        if dx * dx + dy * dy < 0.5 {
            i += 1;
            continue;
        }
        if smooth > 0.0 {
            let next = pts.get(i + 1).copied();
            let (cp1x, cp1y, ncx, ncy);
            match next {
                None => {
                    cp1x = x;
                    cp1y = y;
                    ncx = x;
                    ncy = y;
                }
                Some((nx, ny)) => {
                    let (vx, vy) = (nx - px, ny - py);
                    let (dx0, dx1, dy0, dy1) = (x - px, nx - x, y - py, ny - y);
                    match monotone {
                        Some("x") => {
                            let d = if vx > 0.0 { 1.0 } else { -1.0 };
                            cp1x = x - d * dx0.abs() * smooth;
                            cp1y = y;
                            ncx = x + d * dx1.abs() * smooth;
                            ncy = y;
                        }
                        Some("y") => {
                            let d = if vy > 0.0 { 1.0 } else { -1.0 };
                            cp1x = x;
                            cp1y = y - d * dy0.abs() * smooth;
                            ncx = x;
                            ncy = y + d * dy1.abs() * smooth;
                        }
                        _ => {
                            let lp = (dx0 * dx0 + dy0 * dy0).sqrt();
                            let ln = (dx1 * dx1 + dy1 * dy1).sqrt();
                            let ratio = ln / (ln + lp);
                            let mut nx0 = x + vx * smooth * ratio;
                            let mut ny0 = y + vy * smooth * ratio;
                            nx0 = nx0.min(nx.max(x)).max(nx.min(x));
                            ny0 = ny0.min(ny.max(y)).max(ny.min(y));
                            let (vx, vy) = (nx0 - x, ny0 - y);
                            let mut c1x = x - vx * lp / ln;
                            let mut c1y = y - vy * lp / ln;
                            c1x = c1x.min(px.max(x)).max(px.min(x));
                            c1y = c1y.min(py.max(y)).max(py.min(y));
                            let (vx, vy) = (x - c1x, y - c1y);
                            cp1x = c1x;
                            cp1y = c1y;
                            ncx = x + vx * ln / lp;
                            ncy = y + vy * ln / lp;
                        }
                    }
                }
            }
            path.cubic_to(cp0x, cp0y, cp1x, cp1y, x, y);
            cp0x = ncx;
            cp0y = ncy;
        } else {
            path.line_to(x, y);
        }
        px = x;
        py = y;
        i += 1;
    }
}

/// Reads `symbolSize`: a number or `[w, h]`; functions use `default`.
fn symbol_size(v: &Value, default: f32) -> (f32, f32) {
    match v {
        Value::Number(n) => (*n as f32, *n as f32),
        Value::Array(items) => {
            let w = items.first().and_then(|v| v.num()).unwrap_or(f64::from(default)) as f32;
            let h = items.get(1).and_then(|v| v.num()).map_or(w, |v| v as f32);
            (w, h)
        }
        _ => (default, default),
    }
}

/// Which symbols of a line show: all, or those on labeled categories when too dense.
fn symbols_shown<'a>(
    s: &Series<'_>,
    base: &'a Axis<'_>,
    size: (f32, f32),
    count: usize,
) -> Box<dyn Fn(usize, f64) -> bool + 'a> {
    let opt = s.opt.get("showAllSymbol");
    let auto = opt.str() == Some("auto") || opt.is_null();
    if (opt.truthy() && !auto) || base.scale.kind != Kind::Ordinal {
        return Box::new(|_, _| true);
    }
    if auto {
        let avail = (base.span[1] - base.span[0]).abs() / base.scale.count() as f32;
        let along = if base.horizontal() { size.1 } else { size.0 };
        if along * 1.5 <= avail || count == 0 {
            return Box::new(|_, _| true);
        }
    }
    let labeled: Vec<f64> =
        base.labels.iter().filter(|l| !l.off_interval).map(|l| l.tick).collect();
    Box::new(move |_, v| labeled.contains(&v))
}

/// Where a label goes on a rectangle for `position`, as `ECharts`' `calculateTextPosition`.
fn label_place(r: Rect, pos: &str, d: f32) -> ((f32, f32), Align, VAlign) {
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    match pos {
        "left" => ((r.x - d, cy), Align::Right, VAlign::Middle),
        "right" => ((r.right() + d, cy), Align::Left, VAlign::Middle),
        "top" => ((cx, r.y - d), Align::Center, VAlign::Bottom),
        "bottom" => ((cx, r.bottom() + d), Align::Center, VAlign::Top),
        "insideLeft" => ((r.x + d, cy), Align::Left, VAlign::Middle),
        "insideRight" => ((r.right() - d, cy), Align::Right, VAlign::Middle),
        "insideTop" => ((cx, r.y + d), Align::Center, VAlign::Top),
        "insideBottom" => ((cx, r.bottom() - d), Align::Center, VAlign::Bottom),
        "insideTopLeft" => ((r.x + d, r.y + d), Align::Left, VAlign::Top),
        "insideTopRight" => ((r.right() - d, r.y + d), Align::Right, VAlign::Top),
        "insideBottomLeft" => ((r.x + d, r.bottom() - d), Align::Left, VAlign::Bottom),
        "insideBottomRight" => (
            (r.right() - d, r.bottom() - d),
            Align::Right,
            VAlign::Bottom,
        ),
        _ => ((cx, cy), Align::Center, VAlign::Middle),
    }
}

/// A series label's text: a `formatter` template, or the value.
pub(crate) fn series_label(label: &Value, s: &Series<'_>, i: usize, value: Option<f64>) -> String {
    let d = &s.data[i];
    let name = d.name.clone().unwrap_or_default();
    let value_text = value.map(crate::json::js_number).unwrap_or_else(|| "-".into());
    match label.get("formatter").str() {
        Some(f) => {
            let mut out =
                f.replace("{a}", &s.name).replace("{b}", &name).replace("{c}", &value_text);
            // `{@name}` and `{@[n]}` read dimensions.
            while let Some(start) = out.find("{@") {
                let Some(end) = out[start..].find('}') else {
                    break;
                };
                let key = &out[start + 2..start + end];
                let idx = key
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .parse::<usize>()
                    .ok()
                    .or_else(|| s.dims.iter().position(|d| d == key));
                let v = idx
                    .and_then(|k| d.cells.get(k))
                    .map(|c| match c {
                        Cell::Num(n) => crate::json::js_number(*n),
                        Cell::Str(s) => s.clone(),
                        Cell::None => "-".into(),
                    })
                    .unwrap_or_default();
                out.replace_range(start..start + end + 1, &v);
            }
            out
        }
        // `getDefaultLabel`: the columns `encode.label` names, else the value.
        None => {
            let dims = s.encode_all("label");
            if dims.is_empty() {
                return value_text;
            }
            let texts: Vec<String> = dims
                .iter()
                .map(|&k| match d.cells.get(k) {
                    Some(Cell::Num(n)) => crate::json::js_number(*n),
                    Some(Cell::Str(s)) => s.clone(),
                    _ => String::new(),
                })
                .collect();
            texts.join(" ")
        }
    }
}

fn paint_scatter(
    ctx: &mut Ctx<'_, '_>,
    o: &Value,
    s: &Series<'_>,
    m: &Mapped,
    xa: &Axis<'_>,
    ya: &Axis<'_>,
    clip: Rect,
) {
    let at: Vec<Option<(f32, f32)>> = (m.pts.iter())
        .map(|p| (!p[0].is_nan() && !p[1].is_nan()).then(|| (xa.px(p[0]), ya.px(p[1]))))
        .collect();
    scatter_at(ctx, o, s, &at, clip);
}

/// Draws a scatter series' symbols at `at`, in pixels, one for each item.
pub(crate) fn scatter_at(
    ctx: &mut Ctx<'_, '_>,
    o: &Value,
    s: &Series<'_>,
    at: &[Option<(f32, f32)>],
    clip: Rect,
) {
    let kind = s.opt.get("symbol").str().unwrap_or("circle");
    let size = symbol_size(s.opt.get("symbolSize"), 10.0);
    let item_style = s.opt.get("itemStyle");
    let opacity = item_style.get("opacity").num().unwrap_or(0.8) as f32;
    let by_data = s.opt.get("colorBy").str() == Some("data");
    let bw = item_style.get("borderWidth").num().unwrap_or(0.0) as f32;
    let bc = color_of(item_style.get("borderColor"));
    let visual = super::visualmap::VisualMap::of(o, s.index);
    if is_large(s, 2000.0) && visual.is_none() && size.0 < 4.0 && size.1 < 4.0 {
        // Small symbols in large mode are squares, in one path.
        let mut cov = Coverage::new(clip, ctx.frame.scale());
        let (hw, hh) = (size.0 / 2.0, size.1 / 2.0);
        for &(x, y) in at.iter().flatten() {
            cov.rect(x - hw, y - hh, x + hw, y + hh);
        }
        let c = s.color.color();
        cov.paint(
            ctx.frame,
            Color {
                a: c.a * opacity,
                ..c
            },
            clip,
        );
        return;
    }
    for (i, p) in at.iter().enumerate() {
        let Some(at) = *p else {
            continue;
        };
        if at.0 < clip.x - 0.5
            || at.0 > clip.right() + 0.5
            || at.1 < clip.y - 0.5
            || at.1 > clip.bottom() + 0.5
        {
            continue;
        }
        let item = s.data[i].item;
        let mut fill = if by_data {
            data_color(o, s, i)
        } else {
            s.color.clone()
        };
        if let Some(f) = item.and_then(|it| Fill::of(it.path(&["itemStyle", "color"]))) {
            fill = f;
        }
        if let Some(c) =
            visual.as_ref().and_then(|v| v.recolor(&s.data[i].cells, Some(fill.color())))
        {
            fill = Fill::Solid(c);
        }
        let mut own_size = item
            .map(|it| it.get("symbolSize"))
            .filter(|v| !v.is_null())
            .map_or(size, |v| symbol_size(v, size.0));
        if let Some(d) = visual.as_ref().and_then(|v| v.size(&s.data[i].cells)) {
            own_size = (d, d);
        }
        let own_kind = item.and_then(|it| it.get("symbol").str()).unwrap_or(kind);
        let border = LineStyle::solid(bc.unwrap_or(fill.color()), bw);
        symbol::draw(
            ctx,
            own_kind,
            at,
            own_size,
            &fill.faded(opacity),
            Some(&border),
            0.0,
        );
    }
}

/// `getVisualGradient`: the gradient the visual maps give a line or area along its x or y
/// dimension, laid over the whole chart; a plain color when every stop falls outside it.
fn visual_gradient(
    ctx: &Ctx<'_, '_>,
    visual: &VisualMap,
    s: &Series<'_>,
    xa: &Axis<'_>,
    ya: &Axis<'_>,
) -> Option<Fill> {
    if s.data.is_empty() {
        return None;
    }
    // Without `encode`, a line's dimensions are x then y; maps follow the last by default.
    let dims = s.data.iter().map(|d| d.cells.len()).max().unwrap_or(0).max(2);
    let encode = s.opt.get("encode");
    let on =
        |dim: usize, key: &str| encode.get(key).list().iter().any(|v| v.num() == Some(dim as f64));
    let metas = visual.metas(s.color.color(), dims);
    let (along_x, meta) = metas.iter().rev().find_map(|meta| {
        let along_x = match meta.dim {
            d if !encode.is_null() && on(d, "x") => true,
            d if !encode.is_null() && on(d, "y") => false,
            0 if encode.is_null() => true,
            1 if encode.is_null() => false,
            _ => return None,
        };
        Some((along_x, meta))
    })?;
    let (axis, origin, size) = if along_x {
        (xa, ctx.rect.x, ctx.rect.w)
    } else {
        (ya, ctx.rect.y, ctx.rect.h)
    };
    let mut stops: Vec<(f32, Color)> =
        meta.stops.iter().map(|&(v, c)| (axis.px(v) - origin, c)).collect();
    let mut outer = meta.outer;
    if stops.first().zip(stops.last()).is_some_and(|(a, b)| a.0 > b.0) {
        stops.reverse();
        outer.reverse();
    }
    let clear = Color::hex(0).alpha(0.0);
    let inside = clip_stops(&stops, size);
    let (Some(&(lo, _)), Some(&(hi, _))) = (inside.first(), inside.last()) else {
        let (first, last) = (stops.first()?, stops.last()?);
        let color = if first.0 < 0.0 {
            outer[1].unwrap_or(last.1)
        } else {
            outer[0].unwrap_or(first.1)
        };
        return Some(Fill::Solid(color));
    };
    // Ten pixels on either side, so the outer colors show past the ends.
    let (min, max) = (lo - 10.0, hi + 10.0);
    if max - min < 1e-3 {
        return Some(Fill::Solid(clear));
    }
    let at = |c: f32| (c - min) / (max - min);
    let mut list: Vec<(f32, Color)> = inside.iter().map(|&(c, color)| (at(c), color)).collect();
    list.insert(0, (at(lo), outer[0].unwrap_or(clear)));
    list.push((at(hi), outer[1].unwrap_or(clear)));
    let line = if along_x {
        [min, 0.0, max, 0.0]
    } else {
        [0.0, min, 0.0, max]
    };
    Some(Fill::Linear {
        line,
        stops: list,
        global: true,
    })
}

/// `clipColorStops`: the stops within `0..=size`, with a stop added where the colors cross
/// either end.
fn clip_stops(stops: &[(f32, Color)], size: f32) -> Vec<(f32, Color)> {
    let cut = |a: (f32, Color), b: (f32, Color), at: f32| {
        (at, lerp_colors(&[a.1, b.1], (at - a.0) / (b.0 - a.0)))
    };
    let mut out = Vec::new();
    let (mut before, mut last_in) = (None, None);
    for &stop in stops {
        if stop.0 < 0.0 {
            before = Some(stop);
        } else if stop.0 > size {
            if let Some(prev) = last_in {
                out.push(cut(prev, stop, size));
            } else if let Some(prev) = before {
                out.push(cut(prev, stop, 0.0));
                out.push(cut(prev, stop, size));
            }
            break;
        } else {
            if let Some(prev) = before.take() {
                out.push(cut(prev, stop, 0.0));
            }
            out.push(stop);
            last_in = Some(stop);
        }
    }
    out
}

fn paint_heatmap(
    ctx: &mut Ctx<'_, '_>,
    o: &Value,
    s: &Series<'_>,
    m: &Mapped,
    xa: &Axis<'_>,
    ya: &Axis<'_>,
    clip: Rect,
) {
    let visual = super::visualmap::VisualMap::of(o, s.index);
    let (w, h) = (xa.band(), ya.band());
    for (i, p) in m.pts.iter().enumerate() {
        if p[0].is_nan() || p[1].is_nan() {
            continue;
        }
        let (cx, cy) = (xa.px(p[0]), ya.px(p[1]));
        let base = s.color.color();
        let color = visual
            .as_ref()
            .and_then(|v| v.recolor(&s.data[i].cells, Some(base)))
            .unwrap_or(base);
        let r = Rect::new(cx - w / 2.0, cy - h / 2.0, w, h);
        ctx.fill_rect(r.intersect(clip), &Fill::Solid(color));
        let bw = s.opt.path(&["itemStyle", "borderWidth"]).num().unwrap_or(0.0) as f32;
        if bw > 0.0 {
            let bc =
                color_of(s.opt.path(&["itemStyle", "borderColor"])).unwrap_or(Color::hex(0xffffff));
            ctx.stroke_rect(r, &LineStyle::solid(bc, bw));
        }
        if s.opt.path(&["label", "show"]).truthy() {
            let v = s.data[i].cells.get(2).and_then(Cell::num);
            let text = series_label(s.opt.get("label"), s, i, v);
            let st = ctx.base.with(s.opt.get("label"));
            ctx.text(&text, (cx, cy), Align::Center, VAlign::Middle, &st);
        }
    }
}

fn paint_candles(
    ctx: &mut Ctx<'_, '_>,
    s: &Series<'_>,
    m: &Mapped,
    xa: &Axis<'_>,
    ya: &Axis<'_>,
    clip: Rect,
) {
    let is = s.opt.get("itemStyle");
    let up = color_of(is.get("color")).unwrap_or(Color::hex(0xeb5454));
    let down = color_of(is.get("color0")).unwrap_or(Color::hex(0x47b262));
    let up_border = color_of(is.get("borderColor")).unwrap_or(up);
    let down_border = color_of(is.get("borderColor0")).unwrap_or(down);
    let bw = is.get("borderWidth").num().unwrap_or(1.0) as f32;
    let base = if m.horizontal { ya } else { xa };
    let band = base.band();
    let width = (band * 0.7)
        .min(percent(s.opt.get("barMaxWidth"), f64::from(band)).map_or(f32::INFINITY, |v| v as f32))
        .max(1.0);
    if is_large(s, 600.0) && band * 0.7 <= 1.3 {
        // Thin candles in large mode are lines from low to high, rising and falling in one path each.
        let scale = ctx.frame.scale();
        let (mut rise, mut fall) = (Coverage::new(clip, scale), Coverage::new(clip, scale));
        let mut prev_close = f64::NAN;
        for (i, vals) in m.extra.iter().enumerate() {
            if vals.len() < 4 {
                continue;
            }
            let (open, close, low, high) = (vals[0], vals[1], vals[2], vals[3]);
            let rising = close > open || (close == open && close >= prev_close);
            prev_close = close;
            let c = base.px(m.pts[i][usize::from(m.horizontal)]);
            let cov = if rising { &mut rise } else { &mut fall };
            cov.rect(c - bw / 2.0, ya.px(high), c + bw / 2.0, ya.px(low));
        }
        rise.paint(ctx.frame, up_border, clip);
        fall.paint(ctx.frame, down_border, clip);
        return;
    }
    for (i, vals) in m.extra.iter().enumerate() {
        if vals.len() < 4 {
            continue;
        }
        let c = base.px(m.pts[i][usize::from(m.horizontal)]);
        let (open, close, low, high) = (vals[0], vals[1], vals[2], vals[3]);
        let rising = close > open || (close == open && i > 0);
        let (fill, border) = if rising {
            (up, up_border)
        } else {
            (down, down_border)
        };
        let ls = LineStyle::solid(border, bw);
        let (po, pc, pl, ph) = (ya.px(open), ya.px(close), ya.px(low), ya.px(high));
        let cx = crisp(c, bw, true);
        ctx.line((cx, ph), (cx, po.min(pc)), &ls, clip);
        ctx.line((cx, po.max(pc)), (cx, pl), &ls, clip);
        let r = Rect::new(c - width / 2.0, po.min(pc), width, (po - pc).abs().max(0.5));
        ctx.fill_rect(r.intersect(clip), &Fill::Solid(fill));
        ctx.stroke_rect(r, &ls);
    }
}

fn paint_boxes(
    ctx: &mut Ctx<'_, '_>,
    s: &Series<'_>,
    m: &Mapped,
    xa: &Axis<'_>,
    ya: &Axis<'_>,
    clip: Rect,
) {
    let is = s.opt.get("itemStyle");
    let fill = Fill::of(is.get("color")).unwrap_or(Fill::Solid(Color::hex(0xffffff)));
    let border = color_of(is.get("borderColor")).unwrap_or(s.color.color());
    let bw = is.get("borderWidth").num().unwrap_or(1.0) as f32;
    let ls = LineStyle::solid(border, bw);
    let base = if m.horizontal { ya } else { xa };
    let value = if m.horizontal { xa } else { ya };
    let band = base.band();
    let bwidth = s.opt.get("boxWidth");
    let wmax = percent(bwidth.at(1), f64::from(band)).unwrap_or(f64::from(band) * 0.5) as f32;
    let wmin = percent(bwidth.at(0), f64::from(band)).unwrap_or(7.0) as f32;
    let width = (band / 2.0).clamp(wmin, wmax.max(wmin));
    for (i, vals) in m.extra.iter().enumerate() {
        if vals.len() < 5 {
            continue;
        }
        let c = base.px(m.pts[i][usize::from(m.horizontal)]);
        let v: Vec<f32> = vals.iter().map(|&x| value.px(x)).collect();
        let h = width / 2.0;
        let seg = |a: f32, b: f32, p: f32, q: f32| {
            if m.horizontal {
                ((p, a), (q, b))
            } else {
                ((a, p), (b, q))
            }
        };
        let lines = [
            seg(c - h, c + h, v[0], v[0]),
            seg(c, c, v[0], v[1]),
            seg(c, c, v[3], v[4]),
            seg(c - h, c + h, v[4], v[4]),
            seg(c - h, c + h, v[2], v[2]),
        ];
        let r = if m.horizontal {
            Rect::new(v[1].min(v[3]), c - h, (v[3] - v[1]).abs(), width)
        } else {
            Rect::new(c - h, v[1].min(v[3]), width, (v[3] - v[1]).abs())
        };
        ctx.fill_rect(r.intersect(clip), &fill);
        ctx.stroke_rect(r, &ls);
        for (a, b) in lines {
            ctx.line(a, b, &ls, clip);
        }
    }
}

/// Whether a series draws in large mode: `large` and more items than `largeThreshold`.
fn is_large(s: &Series<'_>, threshold: f64) -> bool {
    s.opt.get("large").truthy()
        && s.data.len() as f64 > s.opt.get("largeThreshold").num().unwrap_or(threshold)
}

/// Where a horizontal slider zoom sits: under the grid, 15 px above the chart's bottom, unless
/// its options place it (`ph` is a placeholder for the default).
fn slider_rect(dz: &Value, grid: Rect, chart: Rect) -> Rect {
    let num = |key: &str, total: f32| match dz.get(key) {
        Value::String(s) if s == "ph" => None,
        v => percent(v, f64::from(total)).map(|v| v as f32),
    };
    let h = num("height", chart.h).unwrap_or(30.0);
    let w = num("width", chart.w);
    let (left, right) = (num("left", chart.w), num("right", chart.w));
    // The browser puts the default box 2 px right of the grid.
    let (x, w) = match (left, right, w) {
        (Some(l), Some(r), None) => (chart.x + l, chart.w - l - r),
        (Some(l), _, w) => (chart.x + l, w.unwrap_or(grid.w)),
        (None, Some(r), w) => {
            let w = w.unwrap_or(grid.w);
            (chart.right() - r - w, w)
        }
        (None, None, w) => (grid.x + 2.0, w.unwrap_or(grid.w)),
    };
    let y = match (num("top", chart.h), num("bottom", chart.h)) {
        (Some(t), _) => chart.y + t,
        (None, Some(b)) => chart.bottom() - b - h,
        (None, None) => chart.bottom() - h - 15.0,
    };
    Rect::new(x, y, w, h)
}

/// The component `opt` refers to: by `index_key`, or by `id_key` among `list`'s ids; else 0.
fn reference(opt: &Value, index_key: &str, id_key: &str, list: &[&Value]) -> usize {
    if let Some(i) = opt.get(index_key).num() {
        return i as usize;
    }
    opt.get(id_key)
        .text()
        .and_then(|id| list.iter().position(|c| c.get("id").text().as_deref() == Some(id.as_str())))
        .unwrap_or(0)
}
