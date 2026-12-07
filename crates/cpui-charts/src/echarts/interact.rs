//! Interaction: what the pointer can reach after a paint ([`Layout`]), the state it changes
//! ([`View`]), and [`Interaction`], which turns pointer input into that state as `ECharts` does:
//! legend toggles, tooltips and axis pointers, wheel zoom and drag pan inside grids, the slider's
//! handles and window, and the toolbox's restore.

use std::f32::consts::TAU;

use cpui_render::{Color, Path, Rect};

use super::cartesian::{Dim, Grids};
use super::draw::{Align, Ctx, LineStyle, Shapes, VAlign};
use super::number::add_commas;
use super::style::{Fill, TextStyle, color_of};
use super::{Cell, Series};
use crate::json::Value;

/// What interaction changes about a chart.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct View {
    /// Legend names whose selection is the opposite of the option's.
    pub toggled: Vec<String>,
    /// Windows of data zooms, by index, in percent: `[start, end]`. `None` keeps the option's.
    pub zoom: Vec<Option<[f64; 2]>>,
    /// The pointer, in frame coordinates, for tooltips and axis pointers.
    pub pointer: Option<(f32, f32)>,
}

impl View {
    /// Whether the legend hides `name`: the option's selection, toggled.
    pub(crate) fn hidden(&self, o: &Value, name: &str) -> bool {
        super::component::deselected(o, name) != self.toggled.iter().any(|t| t == name)
    }
}

/// A shape the pointer can hit.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Shape {
    Rect(Rect),
    Circle((f32, f32), f32),
    Sector {
        c: (f32, f32),
        r0: f32,
        r1: f32,
        a0: f32,
        a1: f32,
    },
}

impl Shape {
    fn contains(&self, (x, y): (f32, f32)) -> bool {
        match *self {
            Shape::Rect(r) => {
                let r = super::draw::normalize(r);
                x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom()
            }
            Shape::Circle((cx, cy), r) => (x - cx).powi(2) + (y - cy).powi(2) <= r * r,
            Shape::Sector { c, r0, r1, a0, a1 } => {
                let (dx, dy) = (x - c.0, y - c.1);
                let d = dx.hypot(dy);
                if d < r0 || d > r1 {
                    return false;
                }
                let (lo, hi) = (a0.min(a1), a0.max(a1));
                if hi - lo >= TAU - 1e-4 {
                    return true;
                }
                let a = dy.atan2(dx);
                // The angle turned into [lo, lo + 2π).
                let a = lo + (a - lo).rem_euclid(TAU);
                a <= hi
            }
        }
    }
}

/// Where a cartesian item sits on its base axis, for axis-triggered tooltips.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spot {
    pub grid: usize,
    pub rect: Rect,
    /// The base axis: its dimension and index.
    pub dim: Dim,
    pub axis: usize,
    /// The item's base value and its position along the base axis.
    pub value: f64,
    pub at: f32,
    /// The width of a category, for shadow pointers.
    pub band: f32,
}

/// An item the pointer can hit.
#[derive(Debug, Clone)]
pub(crate) struct Hit {
    pub shape: Shape,
    pub series: usize,
    pub index: usize,
    pub color: Color,
    pub spot: Option<Spot>,
    /// The item's name and value, when they are not series data (treemap, sunburst).
    pub text: Option<(String, String)>,
}

/// A slider zoom's track and window, in pixels.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SliderSpot {
    pub zoom: usize,
    pub rect: Rect,
    pub lo: f32,
    pub hi: f32,
    pub x0: f32,
    pub x1: f32,
}

/// What a paint left for the pointer to reach.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub(crate) hits: Vec<Hit>,
    pub(crate) legend: Vec<(Rect, String)>,
    pub(crate) sliders: Vec<SliderSpot>,
    /// Inside zooms: the grid they act in, their index, and whether they move along y.
    pub(crate) areas: Vec<(Rect, usize, bool)>,
    pub(crate) toolbox: Vec<(Rect, String)>,
    /// Each data zoom's axes, to move zooms of the same axes together.
    pub(crate) targets: Vec<Vec<(Dim, usize)>>,
    /// Each data zoom's window, in percent.
    pub(crate) windows: Vec<[f64; 2]>,
}

impl Layout {
    /// Whether `at` is over something that reacts to a click.
    pub fn clickable(&self, at: (f32, f32)) -> bool {
        let inside =
            |r: &Rect| at.0 >= r.x && at.0 <= r.right() && at.1 >= r.y && at.1 <= r.bottom();
        self.legend.iter().any(|(r, _)| inside(r))
            || self.toolbox.iter().any(|(r, _)| inside(r))
            || self.sliders.iter().any(|s| inside(&s.rect.union_y(s.rect.y - 7.0)))
    }
}

trait UnionY {
    fn union_y(self, y: f32) -> Rect;
}

impl UnionY for Rect {
    /// The rect grown up to `y`.
    fn union_y(self, y: f32) -> Rect {
        Rect::new(self.x, y.min(self.y), self.w, self.bottom() - y.min(self.y))
    }
}

#[derive(Debug, Clone, Copy)]
enum Drag {
    /// Panning an inside zoom by dragging in its grid.
    Pan {
        zoom: usize,
        last: (f32, f32),
        area: Rect,
        vertical: bool,
    },
    /// A slider's handle: 0 the start, 1 the end.
    Handle {
        zoom: usize,
        end: usize,
        lo: f32,
        hi: f32,
    },
    /// A slider's window, moved as a whole.
    Window {
        zoom: usize,
        last: f32,
        lo: f32,
        hi: f32,
    },
}

/// Pointer input turned into a [`View`], as `ECharts` reacts to it.
///
/// Feed it the [`Layout`] of each paint and the pointer's events; repaint with its view when a
/// method returns `true`.
#[derive(Debug, Default)]
pub struct Interaction {
    /// The state to paint with.
    pub view: View,
    layout: Layout,
    drag: Option<Drag>,
}

impl Interaction {
    /// No interaction yet: the option's state.
    pub fn new() -> Interaction {
        Interaction::default()
    }

    /// Takes the layout of the latest paint.
    pub fn set_layout(&mut self, layout: Layout) {
        self.layout = layout;
    }

    /// The latest paint's layout.
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Each data zoom's window in percent, `[start, end]`, as last painted.
    pub fn zoom_windows(&self) -> &[[f64; 2]] {
        &self.layout.windows
    }

    /// Back to the option's state.
    pub fn reset(&mut self) {
        let pointer = self.view.pointer;
        self.view = View {
            pointer,
            ..View::default()
        };
        self.drag = None;
    }

    fn window(&self, zoom: usize) -> [f64; 2] {
        self.view
            .zoom
            .get(zoom)
            .copied()
            .flatten()
            .or_else(|| self.layout.windows.get(zoom).copied())
            .unwrap_or([0.0, 100.0])
    }

    /// Sets the window of `zoom` and of the zooms of the same axes, kept in 0–100 with its span.
    fn set_window(&mut self, zoom: usize, [mut s, mut e]: [f64; 2]) {
        let span = (e - s).clamp(0.0, 100.0);
        if s < 0.0 {
            (s, e) = (0.0, span);
        }
        if e > 100.0 {
            (s, e) = (100.0 - span, 100.0);
        }
        let targets = self.layout.targets.get(zoom).cloned().unwrap_or_default();
        let n = self.layout.targets.len().max(zoom + 1);
        if self.view.zoom.len() < n {
            self.view.zoom.resize(n, None);
        }
        for (i, t) in self.layout.targets.iter().enumerate() {
            if i == zoom || (!targets.is_empty() && *t == targets) {
                self.view.zoom[i] = Some([s, e]);
            }
        }
        self.view.zoom[zoom] = Some([s, e]);
    }

    /// The pointer moved to `at`, or left (`None`).
    pub fn moved(&mut self, at: Option<(f32, f32)>) -> bool {
        let before = self.view.clone();
        self.view.pointer = at;
        if let (Some(drag), Some((x, y))) = (self.drag, at) {
            match drag {
                Drag::Pan {
                    zoom,
                    last,
                    area,
                    vertical,
                } => {
                    let [s, e] = self.window(zoom);
                    let (delta, length) = if vertical {
                        (y - last.1, area.h)
                    } else {
                        (x - last.0, area.w)
                    };
                    // Dragging right shows what is left of the window; up, what is below.
                    let sign = if vertical { 1.0 } else { -1.0 };
                    let d = f64::from(sign * delta / length.max(1.0)) * (e - s);
                    self.set_window(zoom, [s + d, e + d]);
                    self.drag = Some(Drag::Pan {
                        zoom,
                        last: (x, y),
                        area,
                        vertical,
                    });
                }
                Drag::Handle { zoom, end, lo, hi } => {
                    let p = f64::from((x - lo) / (hi - lo).max(1.0) * 100.0).clamp(0.0, 100.0);
                    let [mut s, mut e] = self.window(zoom);
                    if end == 0 {
                        s = p;
                    } else {
                        e = p;
                    }
                    // Handles pass each other as in ECharts: the window stays ordered.
                    let w = [s.min(e), s.max(e)];
                    let end = if s > e { 1 - end } else { end };
                    self.set_window(zoom, w);
                    self.drag = Some(Drag::Handle { zoom, end, lo, hi });
                }
                Drag::Window { zoom, last, lo, hi } => {
                    let [s, e] = self.window(zoom);
                    let d = f64::from((x - last) / (hi - lo).max(1.0) * 100.0);
                    self.set_window(zoom, [s + d, e + d]);
                    self.drag = Some(Drag::Window {
                        zoom,
                        last: x,
                        lo,
                        hi,
                    });
                }
            }
        }
        self.view != before
    }

    /// The primary button went down at `at`.
    pub fn pressed(&mut self, at: (f32, f32)) -> bool {
        let inside =
            |r: &Rect| at.0 >= r.x && at.0 <= r.right() && at.1 >= r.y && at.1 <= r.bottom();
        if let Some((_, name)) = self.layout.legend.iter().find(|(r, _)| inside(r)) {
            let name = name.clone();
            match self.view.toggled.iter().position(|t| *t == name) {
                Some(i) => {
                    self.view.toggled.remove(i);
                }
                None => self.view.toggled.push(name),
            }
            return true;
        }
        if let Some((_, key)) = self.layout.toolbox.iter().find(|(r, _)| inside(r)) {
            match key.as_str() {
                "restore" => {
                    self.reset();
                    return true;
                }
                "dataZoom:back" => {
                    self.view.zoom.clear();
                    return true;
                }
                _ => return false,
            }
        }
        for s in self.layout.sliders.clone() {
            let near =
                |x: f32| (at.0 - x).abs() <= 6.0 && at.1 >= s.rect.y && at.1 <= s.rect.bottom();
            if near(s.x0) || near(s.x1) {
                let end = usize::from((at.0 - s.x1).abs() < (at.0 - s.x0).abs());
                self.drag = Some(Drag::Handle {
                    zoom: s.zoom,
                    end,
                    lo: s.lo,
                    hi: s.hi,
                });
                return false;
            }
            // The window, or the move bar above it.
            let over =
                at.0 >= s.x0 && at.0 <= s.x1 && at.1 >= s.rect.y - 7.0 && at.1 <= s.rect.bottom();
            if over {
                self.drag = Some(Drag::Window {
                    zoom: s.zoom,
                    last: at.0,
                    lo: s.lo,
                    hi: s.hi,
                });
                return false;
            }
            if inside(&s.rect) {
                // A click on the track centers the window there.
                let [w0, w1] = self.window(s.zoom);
                let p = f64::from((at.0 - s.lo) / (s.hi - s.lo).max(1.0) * 100.0);
                let half = (w1 - w0) / 2.0;
                self.set_window(s.zoom, [p - half, p + half]);
                self.drag = Some(Drag::Window {
                    zoom: s.zoom,
                    last: at.0,
                    lo: s.lo,
                    hi: s.hi,
                });
                return true;
            }
        }
        if let Some(&(area, zoom, vertical)) = self.layout.areas.iter().find(|(r, _, _)| inside(r))
        {
            self.drag = Some(Drag::Pan {
                zoom,
                last: at,
                area,
                vertical,
            });
        }
        false
    }

    /// The primary button went up.
    pub fn released(&mut self) {
        self.drag = None;
    }

    /// The wheel turned by `dy` pixels (positive downwards) at `at`: inside zooms zoom around it.
    pub fn wheel(&mut self, at: (f32, f32), dy: f32) -> bool {
        let inside =
            |r: &Rect| at.0 >= r.x && at.0 <= r.right() && at.1 >= r.y && at.1 <= r.bottom();
        let Some(&(area, zoom, vertical)) = self.layout.areas.iter().find(|(r, _, _)| inside(r))
        else {
            return false;
        };
        if dy == 0.0 {
            return false;
        }
        // ECharts: 1.1 a notch, 1.2 or 1.4 for faster wheels; up zooms in.
        // zrender's `zrDelta` is `wheelDelta / 120`, and Chrome's `wheelDelta` is 1.2 × deltaY.
        let notch = dy.abs() / 100.0;
        let factor = if notch > 3.0 {
            1.4
        } else if notch > 1.0 {
            1.2
        } else {
            1.1
        };
        let scale = if dy < 0.0 { 1.0 / factor } else { factor };
        let [s, e] = self.window(zoom);
        let t = if vertical {
            (area.bottom() - at.1) / area.h.max(1.0)
        } else {
            (at.0 - area.x) / area.w.max(1.0)
        };
        let p = f64::from(t) * (e - s) + s;
        let (mut ns, mut ne) = ((s - p) * scale + p, (e - p) * scale + p);
        if ne - ns > 100.0 {
            (ns, ne) = (0.0, 100.0);
        }
        self.set_window(zoom, [ns.max(0.0).min(ne), ne.min(100.0).max(ns)]);
        true
    }
}

/// The tooltip and axis pointer under the pointer, drawn over the chart.
pub(crate) fn overlay(ctx: &mut Ctx<'_, '_>, o: &Value, series: &[Series<'_>], grids: &Grids<'_>) {
    let Some(at) = ctx.view.pointer else { return };
    let Some(tip) = o.get("tooltip").list().first() else {
        return;
    };
    if tip.get("show").bool() == Some(false) {
        return;
    }
    let trigger = tip.get("trigger").str().unwrap_or("item");
    let hits = std::mem::take(&mut ctx.out.hits);
    let mut rows: Vec<(Color, String, String)> = Vec::new();
    let mut header = String::new();
    let mut border = Color::hex(0xffffff);
    if trigger == "axis" {
        // The grid under the pointer, and its category (or value) nearest the pointer.
        let in_grid = hits.iter().filter_map(|h| h.spot).find(|s| Shape::Rect(s.rect).contains(at));
        if let Some(grid) = in_grid {
            let along = |s: &Spot| if s.dim == Dim::X { at.0 } else { at.1 };
            let best = hits
                .iter()
                .filter_map(|h| h.spot)
                .filter(|s| s.grid == grid.grid && s.dim == grid.dim)
                .min_by(|a, b| (a.at - along(a)).abs().total_cmp(&(b.at - along(b)).abs()));
            if let Some(best) = best {
                axis_pointer(ctx, tip, &best, at);
                header = grids.axis_text(best.dim, best.axis, best.value);
                for h in hits.iter().filter(|h| {
                    h.spot.is_some_and(|s| s.grid == best.grid && (s.at - best.at).abs() < 0.5)
                }) {
                    let Some(s) = series.get(h.series) else {
                        continue;
                    };
                    rows.push((h.color, s.name.clone(), value_text(s, h.index, grids)));
                }
            }
        }
    } else if trigger == "item"
        && let Some(h) = hits.iter().rev().find(|h| h.shape.contains(at))
        && let Some(s) = series.get(h.series)
    {
        border = h.color;
        header = s.name.clone();
        let (name, value) = h.text.clone().unwrap_or_else(|| {
            let d = &s.data[h.index];
            (
                d.name.clone().unwrap_or_default(),
                value_text(s, h.index, grids),
            )
        });
        if s.kind == "pie" || s.kind == "funnel" {
            emphasize(ctx, h);
        }
        rows.push((h.color, name, value));
    }
    ctx.out.hits = hits;
    if rows.is_empty() {
        return;
    }
    tooltip(ctx, tip, at, &header, &rows, border);
}

/// The text of an item's value: its value-axis value, or its numbers joined.
fn value_text(s: &Series<'_>, i: usize, grids: &Grids<'_>) -> String {
    if let Some(v) = grids.item_value(s.index, i) {
        return fmt(v);
    }
    let Some(d) = s.data.get(i) else {
        return String::new();
    };
    let nums: Vec<String> = d.cells.iter().filter_map(Cell::num).map(fmt).collect();
    nums.join(", ")
}

fn fmt(v: f64) -> String {
    if v.is_nan() {
        return "-".into();
    }
    let p = super::number::precision(v).clamp(0, 10);
    add_commas(&format!("{v:.prec$}", prec = p as usize))
}

/// A hovered pie or funnel item grows, as `ECharts`' emphasis scales it.
fn emphasize(ctx: &mut Ctx<'_, '_>, h: &Hit) {
    if let Shape::Sector { c, r0, r1, a0, a1 } = h.shape {
        let mut path = Path::new();
        super::pie::sector(&mut path, c, r0, r1 + 5.0, a0, a1);
        let clip = ctx.clip();
        ctx.fill_path(&path, &Fill::Solid(h.color), clip);
    }
}

fn axis_pointer(ctx: &mut Ctx<'_, '_>, tip: &Value, s: &Spot, at: (f32, f32)) {
    let ap = tip.get("axisPointer");
    let kind = ap.get("type").str().unwrap_or("line");
    let r = s.rect;
    let clip = ctx.clip();
    // Dashed #b9bec9 unless the option says otherwise.
    let mut line = LineStyle::of(ap.get("lineStyle"), Color::hex(0xb9bec9), 1.0);
    if ap.path(&["lineStyle", "type"]).is_null() {
        line.dash = Some(vec![4.0, 2.0]);
    }
    match kind {
        "shadow" => {
            let fill = Fill::of(ap.path(&["shadowStyle", "color"])).unwrap_or(Fill::Solid(Color {
                r: 210.0 / 255.0,
                g: 219.0 / 255.0,
                b: 238.0 / 255.0,
                a: 0.2,
            }));
            let band = if s.dim == Dim::X {
                Rect::new(s.at - s.band / 2.0, r.y, s.band, r.h)
            } else {
                Rect::new(r.x, s.at - s.band / 2.0, r.w, s.band)
            };
            ctx.fill_rect(band, &fill);
        }
        "cross" => {
            ctx.line((r.x, at.1), (r.right(), at.1), &line, clip);
            ctx.line((at.0, r.y), (at.0, r.bottom()), &line, clip);
        }
        "none" => {}
        _ => {
            if s.dim == Dim::X {
                ctx.line((s.at, r.y), (s.at, r.bottom()), &line, clip);
            } else {
                ctx.line((r.x, s.at), (r.right(), s.at), &line, clip);
            }
        }
    }
}

/// `ECharts`' default tooltip: a white box with a header, then a colored marker, a name and a
/// bold value per row; beside the pointer, flipped to stay in the chart.
fn tooltip(
    ctx: &mut Ctx<'_, '_>,
    tip: &Value,
    at: (f32, f32),
    header: &str,
    rows: &[(Color, String, String)],
    border: Color,
) {
    let st = TextStyle {
        size: 14.0,
        color: Color::hex(0x666666),
        weight: 400,
        line_height: None,
    }
    .with(tip.get("textStyle"));
    let bold = TextStyle {
        weight: 900,
        color: Color::hex(0x666666),
        ..st
    };
    let pad = 10.0;
    let line = st.size;
    let gap = 10.0;
    let head_w = if header.is_empty() {
        0.0
    } else {
        ctx.measure(header, &st)
    };
    let row_w = rows
        .iter()
        .map(|(_, n, v)| {
            10.0 + 4.0
                + ctx.measure(n, &st)
                + if v.is_empty() {
                    0.0
                } else {
                    20.0 + ctx.measure(v, &bold)
                }
        })
        .fold(0.0, f32::max);
    let w = head_w.max(row_w) + pad * 2.0;
    let head_h = if header.is_empty() { 0.0 } else { line + gap };
    let h =
        head_h + rows.len() as f32 * line + (rows.len().saturating_sub(1)) as f32 * gap + pad * 2.0;
    let r = ctx.rect;
    let mut x = at.0 + 20.0;
    let mut y = at.1 + 20.0;
    if x + w > r.right() {
        x = at.0 - 20.0 - w;
    }
    if y + h > r.bottom() {
        y = at.1 - 20.0 - h;
    }
    let (x, y) = (x.max(r.x), y.max(r.y));
    let bg = Fill::of(tip.get("backgroundColor")).unwrap_or(Fill::Solid(Color::hex(0xffffff)));
    let border = color_of(tip.get("borderColor")).unwrap_or(border);
    let rect = Rect::new(x, y, w, h);
    // A soft shadow, then the box.
    for (grow, a) in [(3.0, 0.04), (2.0, 0.06), (1.0, 0.08)] {
        let s = Rect::new(x - grow, y - grow + 1.0, w + grow * 2.0, h + grow * 2.0);
        ctx.fill_round_rect(
            s,
            [4.0 + grow; 4],
            &Fill::Solid(Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a,
            }),
        );
    }
    ctx.fill_round_rect(rect, [4.0; 4], &bg);
    let mut path = Path::new();
    super::draw::round_rect(
        &mut path,
        Rect::new(x + 0.5, y + 0.5, w - 1.0, h - 1.0),
        [4.0; 4],
    );
    let clip = ctx.clip();
    ctx.stroke_path(&path, &LineStyle::solid(border, 1.0), clip);
    let mut ty = y + pad;
    if !header.is_empty() {
        ctx.text(
            header,
            (x + pad, ty + line / 2.0),
            Align::Left,
            VAlign::Middle,
            &st,
        );
        ty += line + gap;
    }
    for (c, name, value) in rows {
        let cy = ty + line / 2.0;
        let mut dot = Path::new();
        dot.circle(x + pad + 5.0, cy, 5.0);
        ctx.fill_path(&dot, &Fill::Solid(*c), clip);
        ctx.text(name, (x + pad + 14.0, cy), Align::Left, VAlign::Middle, &st);
        if !value.is_empty() {
            ctx.text(
                value,
                (x + w - pad, cy),
                Align::Right,
                VAlign::Middle,
                &bold,
            );
        }
        ty += line + gap;
    }
}
