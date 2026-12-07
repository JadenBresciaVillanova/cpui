//! The drawing context: text placed as zrender places it, and shapes.

use cpui_render::{Color, FillRule, Font, FontKind, FontWeight, Frame, Path, Rect, Stroke};

use super::style::{Fill, TextStyle, plain};
use crate::json::Value;

/// Horizontal text alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Vertical text alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Middle,
    Bottom,
}

impl Align {
    pub fn of(v: &Value) -> Option<Align> {
        match v.str()? {
            "left" | "start" => Some(Align::Left),
            "center" | "middle" => Some(Align::Center),
            "right" | "end" => Some(Align::Right),
            _ => None,
        }
    }
}

/// A line style: color, width and dash pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct LineStyle {
    pub color: Color,
    pub width: f32,
    pub dash: Option<Vec<f32>>,
    pub opacity: f32,
}

impl LineStyle {
    /// Reads `lineStyle`-like options over defaults.
    pub fn of(v: &Value, color: Color, width: f32) -> LineStyle {
        let width = v.get("width").num().map_or(width, |w| w as f32);
        let color = super::style::color_of(v.get("color")).unwrap_or(color);
        let opacity = v.get("opacity").num().map_or(1.0, |o| o as f32);
        LineStyle {
            color,
            width,
            dash: dash(v.get("type"), width),
            opacity,
        }
    }

    /// The color with the opacity applied.
    pub fn ink(&self) -> Color {
        self.color.alpha(self.color.a * self.opacity)
    }
}

/// zrender's `normalizeLineDash`.
pub fn dash(kind: &Value, width: f32) -> Option<Vec<f32>> {
    if width <= 0.0 {
        return None;
    }
    match kind {
        Value::String(s) if s == "dashed" => Some(vec![4.0 * width, 2.0 * width]),
        Value::String(s) if s == "dotted" => Some(vec![width]),
        Value::Number(n) => Some(vec![*n as f32]),
        Value::Array(items) => {
            let d: Vec<f32> = items.iter().filter_map(|i| i.num()).map(|n| n as f32).collect();
            (!d.is_empty() && d.iter().any(|&x| x > 0.0)).then_some(d)
        }
        _ => None,
    }
}

/// The frame, the chart's area and font, scratch paths, the interaction state to draw and
/// what the pointer can reach once drawn.
pub struct Ctx<'f, 'a> {
    pub frame: &'f mut Frame<'a>,
    pub rect: Rect,
    pub font: FontKind,
    pub base: TextStyle,
    pub path: Path,
    lines: Vec<Stroke>,
    pub view: super::interact::View,
    pub out: super::interact::Layout,
}

impl<'f, 'a> Ctx<'f, 'a> {
    pub fn new(frame: &'f mut Frame<'a>, rect: Rect, font: FontKind, base: TextStyle) -> Self {
        Ctx {
            frame,
            rect,
            font,
            base,
            path: Path::new(),
            lines: Vec::new(),
            view: super::interact::View::default(),
            out: super::interact::Layout::default(),
        }
    }

    pub fn clip(&self) -> Rect {
        self.rect
    }

    fn face(&self, st: &TextStyle) -> Font {
        Font::new(self.font, st.size).weight(FontWeight(st.weight))
    }

    /// The width of the widest line of `text`.
    pub fn measure(&mut self, text: &str, st: &TextStyle) -> f32 {
        let face = self.face(st);
        text.split('\n').map(|l| self.frame.measure(face, l)).fold(0.0, f32::max)
    }

    /// The size of `text`'s box.
    pub fn text_size(&mut self, text: &str, st: &TextStyle) -> (f32, f32) {
        let w = self.measure(text, st);
        (w, st.line() * text.split('\n').count() as f32)
    }

    /// Draws `text` with its anchor at `(x, y)` (chart coordinates are frame coordinates);
    /// returns its box.
    pub fn text(
        &mut self,
        text: &str,
        (x, y): (f32, f32),
        align: Align,
        valign: VAlign,
        st: &TextStyle,
    ) -> Rect {
        let text = plain(text);
        let face = self.face(st);
        let metrics = self.frame.metrics(face);
        let lh = st.line();
        let lines: Vec<&str> = text.split('\n').collect();
        let height = lh * lines.len() as f32;
        let top = match valign {
            VAlign::Top => y,
            VAlign::Middle => y - height / 2.0,
            VAlign::Bottom => y - height,
        };
        let clip = self.rect;
        let mut bounds: Option<Rect> = None;
        for (i, line) in lines.iter().enumerate() {
            let w = self.frame.measure(face, line);
            let left = match align {
                Align::Left => x,
                Align::Center => x - w / 2.0,
                Align::Right => x - w,
            };
            // Canvas `textBaseline: middle` as Chrome draws it: half the x-height above the
            // baseline sits at the line's center.
            let center = top + lh * (i as f32 + 0.5);
            let baseline = center + metrics.x_height / 2.0;
            if st.color.a > 0.0 && !line.is_empty() {
                self.frame.text(face, (left, baseline), line, st.color, clip);
            }
            let r = Rect::new(left, top + lh * i as f32, w, lh);
            bounds = Some(bounds.map_or(r, |b| union(b, r)));
        }
        bounds.unwrap_or(Rect::new(x, top, 0.0, height))
    }

    /// Fills a rectangle.
    pub fn fill_rect(&mut self, r: Rect, fill: &Fill) {
        let r = normalize(r);
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        match fill {
            Fill::Solid(c) => {
                if c.a > 0.0 {
                    self.path.clear();
                    self.path.rect(r);
                    let clip = self.rect;
                    self.frame.fill_path(
                        &self.path,
                        &cpui_render::Paint::solid(*c),
                        FillRule::NonZero,
                        clip,
                    );
                }
            }
            _ => {
                self.path.clear();
                self.path.rect(r);
                let paint = fill.paint(r, (self.rect.x, self.rect.y));
                let clip = self.rect;
                self.frame.fill_path(&self.path, &paint, FillRule::NonZero, clip);
            }
        }
    }

    /// Fills a rectangle with corner radii (top left, top right, bottom right, bottom left).
    pub fn fill_round_rect(&mut self, r: Rect, radii: [f32; 4], fill: &Fill) {
        let r = normalize(r);
        if radii.iter().all(|&x| x <= 0.0) {
            return self.fill_rect(r, fill);
        }
        self.path.clear();
        round_rect(&mut self.path, r, radii);
        self.fill_current(fill, r);
    }

    /// Fills the scratch path with `fill`, its gradient spanning `bounds`.
    pub fn fill_current(&mut self, fill: &Fill, bounds: Rect) {
        let paint = fill.paint(bounds, (self.rect.x, self.rect.y));
        let clip = self.rect;
        self.frame.fill_path(&self.path, &paint, FillRule::NonZero, clip);
    }

    /// Fills `path` with `fill`, its gradient spanning the path's bounds.
    pub fn fill_path(&mut self, path: &Path, fill: &Fill, clip: Rect) {
        let Some(bounds) = path.bounds() else { return };
        let paint = fill.paint(bounds, (self.rect.x, self.rect.y));
        self.frame.fill_path(path, &paint, FillRule::NonZero, clip.intersect(self.rect));
    }

    /// Strokes the outline of `path`.
    pub fn stroke_path(&mut self, path: &Path, st: &LineStyle, clip: Rect) {
        if st.width <= 0.0 {
            return;
        }
        let clip = clip.intersect(self.rect);
        match &st.dash {
            None => self.frame.stroke_path(path, st.width, st.ink(), clip),
            Some(d) => {
                let mut contours: Vec<(Vec<(f32, f32)>, bool)> = Vec::new();
                path.flatten(1.0, 0.2, |pts, closed| {
                    contours.push((pts.to_vec(), closed))
                });
                for (mut pts, closed) in contours {
                    if closed && let Some(&first) = pts.first() {
                        pts.push(first);
                    }
                    self.dashed(&pts, st, d, clip);
                }
            }
        }
    }

    /// Strokes a polyline.
    pub fn polyline(&mut self, pts: &[(f32, f32)], st: &LineStyle, clip: Rect) {
        if pts.len() < 2 || st.width <= 0.0 {
            return;
        }
        let clip = clip.intersect(self.rect);
        if let Some(d) = &st.dash {
            let d = d.clone();
            return self.dashed(pts, st, &d, clip);
        }
        self.lines.clear();
        self.lines
            .extend(pts.windows(2).map(|w| Stroke::Line(w[0].0, w[0].1, w[1].0, w[1].1)));
        let lines = std::mem::take(&mut self.lines);
        self.frame.stroke(&lines, st.width, st.ink(), clip);
        self.lines = lines;
    }

    fn dashed(&mut self, pts: &[(f32, f32)], st: &LineStyle, dash: &[f32], clip: Rect) {
        let pattern: Vec<f32> = if dash.len() % 2 == 1 {
            dash.repeat(2)
        } else {
            dash.to_vec()
        };
        let total: f32 = pattern.iter().sum();
        if total <= 0.0 {
            return;
        }
        let mut lines = Vec::new();
        let (mut idx, mut left) = (0usize, pattern[0]);
        for w in pts.windows(2) {
            let (x0, y0, x1, y1) = (w[0].0, w[0].1, w[1].0, w[1].1);
            let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
            let mut at = 0.0;
            while at < len {
                let step = left.min(len - at);
                if idx % 2 == 0 {
                    let (t0, t1) = (at / len, (at + step) / len);
                    lines.push((
                        x0 + (x1 - x0) * t0,
                        y0 + (y1 - y0) * t0,
                        x0 + (x1 - x0) * t1,
                        y0 + (y1 - y0) * t1,
                    ));
                }
                at += step;
                left -= step;
                if left <= 1e-4 {
                    idx = (idx + 1) % pattern.len();
                    left = pattern[idx];
                }
            }
        }
        // Butt ends: dashes are quads, not round-capped lines.
        let hw = st.width / 2.0;
        self.path.clear();
        for (x0, y0, x1, y1) in lines {
            let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
            if len < 1e-3 {
                continue;
            }
            let (nx, ny) = (-(y1 - y0) / len * hw, (x1 - x0) / len * hw);
            self.path.move_to(x0 + nx, y0 + ny);
            self.path.line_to(x1 + nx, y1 + ny);
            self.path.line_to(x1 - nx, y1 - ny);
            self.path.line_to(x0 - nx, y0 - ny);
            self.path.close();
        }
        self.frame.fill_path(
            &self.path,
            &cpui_render::Paint::solid(st.ink()),
            FillRule::NonZero,
            clip,
        );
    }

    /// A straight line with butt ends, as canvas draws it.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), st: &LineStyle, clip: Rect) {
        if st.width <= 0.0 {
            return;
        }
        let clip = clip.intersect(self.rect);
        if let Some(d) = &st.dash {
            let d = d.clone();
            return self.dashed(&[a, b], st, &d, clip);
        }
        let hw = st.width / 2.0;
        if a.1 == b.1 {
            let r = Rect::new(a.0.min(b.0), a.1 - hw, (b.0 - a.0).abs(), st.width);
            return self.fill_rect(r.intersect(clip), &Fill::Solid(st.ink()));
        }
        if a.0 == b.0 {
            let r = Rect::new(a.0 - hw, a.1.min(b.1), st.width, (b.1 - a.1).abs());
            return self.fill_rect(r.intersect(clip), &Fill::Solid(st.ink()));
        }
        let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        let (nx, ny) = (-(b.1 - a.1) / len * hw, (b.0 - a.0) / len * hw);
        self.path.clear();
        self.path.move_to(a.0 + nx, a.1 + ny);
        self.path.line_to(b.0 + nx, b.1 + ny);
        self.path.line_to(b.0 - nx, b.1 - ny);
        self.path.line_to(a.0 - nx, a.1 - ny);
        self.path.close();
        self.frame.fill_path(
            &self.path,
            &cpui_render::Paint::solid(st.ink()),
            FillRule::NonZero,
            clip,
        );
    }

    /// Strokes a rectangle's outline inside-out as canvas does: centered on its edges.
    pub fn stroke_rect(&mut self, r: Rect, st: &LineStyle) {
        let r = normalize(r);
        let clip = self.rect;
        let pts = [
            (r.x, r.y),
            (r.right(), r.y),
            (r.right(), r.bottom()),
            (r.x, r.bottom()),
            (r.x, r.y),
        ];
        if st.dash.is_some() {
            return self.polyline(&pts, st, clip);
        }
        let hw = st.width / 2.0;
        self.path.clear();
        self.path.rect(Rect::new(
            r.x - hw,
            r.y - hw,
            r.w + st.width,
            r.h + st.width,
        ));
        // The inner edge, reversed, cuts the hole.
        let inner = Rect::new(r.x + hw, r.y + hw, r.w - st.width, r.h - st.width);
        if inner.w > 0.0 && inner.h > 0.0 {
            self.path.move_to(inner.x, inner.y);
            self.path.line_to(inner.x, inner.bottom());
            self.path.line_to(inner.right(), inner.bottom());
            self.path.line_to(inner.right(), inner.y);
            self.path.close();
        }
        self.frame.fill_path(
            &self.path,
            &cpui_render::Paint::solid(st.ink()),
            FillRule::NonZero,
            clip,
        );
    }
}

/// Adds a rounded rectangle to `path`.
pub fn round_rect(path: &mut Path, r: Rect, radii: [f32; 4]) {
    let max = (r.w.min(r.h) / 2.0).max(0.0);
    let [tl, tr, br, bl] = radii.map(|x| x.clamp(0.0, max));
    use std::f32::consts::{FRAC_PI_2, PI};
    path.move_to(r.x + tl, r.y);
    path.line_to(r.right() - tr, r.y);
    if tr > 0.0 {
        path.arc(r.right() - tr, r.y + tr, tr, -FRAC_PI_2, 0.0);
    }
    path.line_to(r.right(), r.bottom() - br);
    if br > 0.0 {
        path.arc(r.right() - br, r.bottom() - br, br, 0.0, FRAC_PI_2);
    }
    path.line_to(r.x + bl, r.bottom());
    if bl > 0.0 {
        path.arc(r.x + bl, r.bottom() - bl, bl, FRAC_PI_2, PI);
    }
    path.line_to(r.x, r.y + tl);
    if tl > 0.0 {
        path.arc(r.x + tl, r.y + tl, tl, PI, PI + FRAC_PI_2);
    }
    path.close();
}

/// Makes the width and height positive.
pub fn normalize(r: Rect) -> Rect {
    let (x, w) = if r.w < 0.0 {
        (r.x + r.w, -r.w)
    } else {
        (r.x, r.w)
    };
    let (y, h) = if r.h < 0.0 {
        (r.y + r.h, -r.h)
    } else {
        (r.y, r.h)
    };
    Rect::new(x, y, w, h)
}

/// The smallest rectangle holding both.
pub fn union(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(
        x,
        y,
        a.right().max(b.right()) - x,
        a.bottom().max(b.bottom()) - y,
    )
}

/// zrender's `subPixelOptimize`: puts a line of `width` on whole or half pixels so it is crisp.
pub fn crisp(position: f32, width: f32, positive: bool) -> f32 {
    let doubled = (position * 2.0).round();
    if (doubled + width.round()) % 2.0 == 0.0 {
        doubled / 2.0
    } else {
        (doubled + if positive { 1.0 } else { -1.0 }) / 2.0
    }
}

/// Reads `borderRadius`: a number or four numbers.
pub fn radii(v: &Value) -> [f32; 4] {
    match v {
        Value::Number(n) => [*n as f32; 4],
        Value::Array(items) => {
            let g = |i: usize| items.get(i).and_then(|v| v.num()).unwrap_or(0.0) as f32;
            [g(0), g(1), g(2), g(3)]
        }
        _ => [0.0; 4],
    }
}

/// Coverage summed over a pixel grid, for marks too many to fill one by one (ECharts' large
/// mode, one path of thousands of shapes). Each rect adds its area per pixel, at least one
/// pixel wide and tall as the browser rasterizes slivers, and the sum clamped to one is the
/// alpha of a single color: the union of the shapes where they pile up.
pub struct Coverage {
    x0: i32,
    y0: i32,
    w: usize,
    h: usize,
    scale: f32,
    direct: Vec<f32>,
    /// Full-row coverage started (+) and ended (−) per row, summed down each column.
    diff: Vec<f32>,
}

impl Coverage {
    pub fn new(clip: Rect, scale: f32) -> Coverage {
        let x0 = (clip.x * scale).floor() as i32;
        let y0 = (clip.y * scale).floor() as i32;
        let w = ((clip.right() * scale).ceil() as i32 - x0).max(0) as usize;
        let h = ((clip.bottom() * scale).ceil() as i32 - y0).max(0) as usize;
        Coverage {
            x0,
            y0,
            w,
            h,
            scale,
            direct: vec![0.0; w * h],
            diff: vec![0.0; w * h],
        }
    }

    /// Adds the rect from `(x0, y0)` to `(x1, y1)` in logical pixels.
    pub fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let s = self.scale;
        let (mut x0, mut x1) = (
            x0.min(x1) * s - self.x0 as f32,
            x0.max(x1) * s - self.x0 as f32,
        );
        let (mut y0, mut y1) = (
            y0.min(y1) * s - self.y0 as f32,
            y0.max(y1) * s - self.y0 as f32,
        );
        if x1 - x0 < 1.0 {
            let c = (x0 + x1) / 2.0;
            (x0, x1) = (c - 0.5, c + 0.5);
        }
        if y1 - y0 < 1.0 {
            let c = (y0 + y1) / 2.0;
            (y0, y1) = (c - 0.5, c + 0.5);
        }
        let (w, h) = (self.w as f32, self.h as f32);
        let (x0, x1, y0, y1) = (x0.max(0.0), x1.min(w), y0.max(0.0), y1.min(h));
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let (c0, c1) = (x0 as usize, (x1.ceil() as usize).min(self.w));
        let (r0, r1) = (y0 as usize, (y1.ceil() as usize).min(self.h));
        let w = self.w;
        for c in c0..c1 {
            let cx = x1.min((c + 1) as f32) - x0.max(c as f32);
            if r1 - r0 == 1 {
                self.direct[r0 * w + c] += cx * (y1 - y0);
                continue;
            }
            self.direct[r0 * w + c] += cx * ((r0 + 1) as f32 - y0);
            self.direct[(r1 - 1) * w + c] += cx * (y1 - (r1 - 1) as f32);
            if r1 - r0 > 2 {
                self.diff[(r0 + 1) * w + c] += cx;
                self.diff[(r1 - 1) * w + c] -= cx;
            }
        }
    }

    /// Draws the coverage in `color`.
    pub fn paint(&self, frame: &mut Frame<'_>, color: Color, clip: Rect) {
        if self.w == 0 || self.h == 0 {
            return;
        }
        let rgb = [color.r, color.g, color.b].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        let mut rgba = vec![0u8; self.w * self.h * 4];
        let mut run = vec![0.0f32; self.w];
        for r in 0..self.h {
            for c in 0..self.w {
                let i = r * self.w + c;
                run[c] += self.diff[i];
                let a = (run[c] + self.direct[i]).clamp(0.0, 1.0) * color.a;
                if a > 0.0 {
                    rgba[i * 4..i * 4 + 4].copy_from_slice(&[
                        rgb[0],
                        rgb[1],
                        rgb[2],
                        (a * 255.0).round() as u8,
                    ]);
                }
            }
        }
        let at = (self.x0 as f32 / self.scale, self.y0 as f32 / self.scale);
        frame.pixels(at, self.w as u32, self.h as u32, &rgba, clip);
    }
}
