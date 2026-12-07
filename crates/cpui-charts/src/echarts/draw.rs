//! The drawing context: text placed as zrender places it, and shapes.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use cpui_render::{
    Color, FillRule, Font, FontKind, FontWeight, Frame, LineCap, LineJoin, Path, Rect, StrokeStyle,
};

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

impl VAlign {
    /// A `verticalAlign` or `baseline` option.
    pub fn of(v: &Value) -> Option<VAlign> {
        match v.str()? {
            "top" => Some(VAlign::Top),
            "middle" => Some(VAlign::Middle),
            "bottom" => Some(VAlign::Bottom),
            _ => None,
        }
    }
}

/// `AxisBuilder.innerTextLayout`: the turn of a label in the frame of an axis turned by
/// `axis` radians, and its alignment, for a label turned `text` radians on screen on the side
/// `direction` of the axis.
pub fn inner_text_layout(axis: f32, text: f32, direction: f32) -> (f32, Align, VAlign) {
    let diff = (text - axis).rem_euclid(TAU);
    let near = |a: f32| a.abs() < 1e-4;
    let (align, valign) = if near(diff) || near(diff - TAU) {
        (
            Align::Center,
            if direction > 0.0 {
                VAlign::Top
            } else {
                VAlign::Bottom
            },
        )
    } else if near(diff - PI) {
        (
            Align::Center,
            if direction > 0.0 {
                VAlign::Bottom
            } else {
                VAlign::Top
            },
        )
    } else if diff > 0.0 && diff < PI {
        (
            if direction > 0.0 {
                Align::Right
            } else {
                Align::Left
            },
            VAlign::Middle,
        )
    } else {
        (
            if direction > 0.0 {
                Align::Left
            } else {
                Align::Right
            },
            VAlign::Middle,
        )
    };
    (diff, align, valign)
}

/// A line style: color, width, dash pattern, and the shape of ends and corners.
#[derive(Debug, Clone, PartialEq)]
pub struct LineStyle {
    pub color: Color,
    pub width: f32,
    pub dash: Option<Vec<f32>>,
    pub opacity: f32,
    /// `cap`: the shape of open ends.
    pub cap: LineCap,
    /// `join`: the shape of corners.
    pub join: LineJoin,
    /// `miterLimit`.
    pub miter_limit: f32,
    /// `dashOffset`.
    pub dash_offset: f32,
}

impl LineStyle {
    /// A solid line `width` pixels wide with the canvas defaults zrender keeps: flat ends, and
    /// sharp corners up to a miter limit of 10.
    pub fn solid(color: Color, width: f32) -> LineStyle {
        LineStyle {
            color,
            width,
            dash: None,
            opacity: 1.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit: 10.0,
            dash_offset: 0.0,
        }
    }

    /// Reads `lineStyle`-like options over defaults.
    pub fn of(v: &Value, color: Color, width: f32) -> LineStyle {
        let width = v.get("width").num().map_or(width, |w| w as f32);
        let color = super::style::color_of(v.get("color")).unwrap_or(color);
        LineStyle {
            dash: dash(v.get("type"), width),
            opacity: v.get("opacity").num().map_or(1.0, |o| o as f32),
            cap: match v.get("cap").str() {
                Some("round") => LineCap::Round,
                Some("square") => LineCap::Square,
                _ => LineCap::Butt,
            },
            join: match v.get("join").str() {
                Some("round") => LineJoin::Round,
                Some("bevel") => LineJoin::Bevel,
                _ => LineJoin::Miter,
            },
            miter_limit: v.get("miterLimit").num().map_or(10.0, |m| m as f32),
            dash_offset: v.get("dashOffset").num().map_or(0.0, |d| d as f32),
            ..LineStyle::solid(color, width)
        }
    }

    /// The color with the opacity applied.
    pub fn ink(&self) -> Color {
        self.color.alpha(self.color.a * self.opacity)
    }

    /// The renderer's stroke.
    pub fn stroke(&self) -> StrokeStyle<'_> {
        let style = StrokeStyle::new(self.width)
            .cap(self.cap)
            .join(self.join)
            .miter_limit(self.miter_limit);
        match &self.dash {
            Some(d) => style.dash(d, self.dash_offset),
            None => style,
        }
    }
}

/// zrender's `normalizeLineDash`, odd patterns doubled as a canvas doubles them.
pub fn dash(kind: &Value, width: f32) -> Option<Vec<f32>> {
    if width <= 0.0 {
        return None;
    }
    even(match kind {
        Value::String(s) if s == "dashed" => Some(vec![4.0 * width, 2.0 * width]),
        Value::String(s) if s == "dotted" => Some(vec![width]),
        Value::Number(n) => Some(vec![*n as f32]),
        Value::Array(items) => {
            let d: Vec<f32> = items.iter().filter_map(|i| i.num()).map(|n| n as f32).collect();
            (!d.is_empty() && d.iter().any(|&x| x > 0.0)).then_some(d)
        }
        _ => None,
    })
}

/// A dash pattern of an even count, or none when it has nothing to draw.
fn even(pattern: Option<Vec<f32>>) -> Option<Vec<f32>> {
    let d = pattern?;
    if d.iter().any(|x| !x.is_finite() || *x < 0.0) || d.iter().sum::<f32>() <= 0.0 {
        return None;
    }
    Some(if d.len() % 2 == 1 { d.repeat(2) } else { d })
}

/// The shapes `ECharts` builds from its own primitives, on top of [`Path`]'s.
pub trait Shapes {
    /// A closed rectangle, clockwise.
    fn rect(&mut self, r: Rect) -> &mut Self;
    /// A closed circle, clockwise.
    fn circle(&mut self, cx: f32, cy: f32, r: f32) -> &mut Self;
    /// A closed circle, counterclockwise: a hole in a clockwise shape.
    fn circle_reversed(&mut self, cx: f32, cy: f32, r: f32) -> &mut Self;
}

impl Shapes for Path {
    fn rect(&mut self, r: Rect) -> &mut Self {
        self.move_to(r.x, r.y)
            .line_to(r.right(), r.y)
            .line_to(r.right(), r.bottom())
            .line_to(r.x, r.bottom())
            .close()
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32) -> &mut Self {
        self.close();
        self.arc((cx, cy), r, 0.0, TAU).close()
    }

    fn circle_reversed(&mut self, cx: f32, cy: f32, r: f32) -> &mut Self {
        self.close();
        self.arc((cx, cy), r, 0.0, -TAU).close()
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
    pub view: super::interact::View,
    pub out: super::interact::Layout,
    /// The boxes components laid out by a coordinate system sit in, by kind and index: a grid
    /// in a matrix cell, for one.
    pub boxes: std::collections::HashMap<(&'static str, usize), Rect>,
}

impl<'f, 'a> Ctx<'f, 'a> {
    pub fn new(frame: &'f mut Frame<'a>, rect: Rect, font: FontKind, base: TextStyle) -> Self {
        Ctx {
            frame,
            rect,
            font,
            base,
            path: Path::new(),
            view: super::interact::View::default(),
            out: super::interact::Layout::default(),
            boxes: std::collections::HashMap::new(),
        }
    }

    /// The box component `kind` number `i` is laid out in: its cell when a coordinate system
    /// places it, else the chart.
    pub fn container(&self, kind: &'static str, i: usize) -> Rect {
        self.boxes.get(&(kind, i)).copied().unwrap_or(self.rect)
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

    /// Draws `text` as [`Self::text`] does, turned `rotation` radians about its anchor
    /// `(x, y)`, counterclockwise as `ECharts` turns, and aligned in its own turned frame;
    /// returns the smallest upright rectangle around it.
    pub fn text_turned(
        &mut self,
        text: &str,
        (x, y): (f32, f32),
        align: Align,
        valign: VAlign,
        st: &TextStyle,
        rotation: f32,
    ) -> Rect {
        let turn = rotation.rem_euclid(TAU);
        if !turn.is_finite() || turn < 1e-5 || TAU - turn < 1e-5 {
            return self.text(text, (x, y), align, valign, st);
        }
        let text = plain(text);
        let face = self.face(st);
        let metrics = self.frame.metrics(face);
        let lh = st.line();
        let lines: Vec<&str> = text.split('\n').collect();
        let height = lh * lines.len() as f32;
        let top = match valign {
            VAlign::Top => 0.0,
            VAlign::Middle => -height / 2.0,
            VAlign::Bottom => -height,
        };
        // zrender's rotation matrix: counterclockwise on screen, y pointing down.
        let (sin, cos) = rotation.sin_cos();
        let clip = self.rect;
        let mut widest = 0.0f32;
        for (i, line) in lines.iter().enumerate() {
            let w = self.frame.measure(face, line);
            widest = widest.max(w);
            let left = match align {
                Align::Left => 0.0,
                Align::Center => -w / 2.0,
                Align::Right => -w,
            };
            let baseline = top + lh * (i as f32 + 0.5) + metrics.x_height / 2.0;
            if st.color.a > 0.0 && !line.is_empty() {
                let at = (
                    x + cos * left + sin * baseline,
                    y - sin * left + cos * baseline,
                );
                (self.frame).text_rotated(face, at, line, -rotation, st.color, clip);
            }
        }
        turned_box((x, y), widest, height, align, valign, rotation)
    }

    /// Fills a rectangle.
    pub fn fill_rect(&mut self, r: Rect, fill: &Fill) {
        let r = normalize(r);
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let mut path = std::mem::take(&mut self.path);
        path.clear();
        path.rect(r);
        let clip = self.rect;
        self.fill_over(&path, fill, r, clip);
        self.path = path;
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
        let path = std::mem::take(&mut self.path);
        let clip = self.rect;
        self.fill_over(&path, fill, bounds, clip);
        self.path = path;
    }

    /// Fills `path` with `fill`, its gradient spanning the path's bounds.
    pub fn fill_path(&mut self, path: &Path, fill: &Fill, clip: Rect) {
        let Some(bounds) = path.bounds() else { return };
        self.fill_over(path, fill, bounds, clip);
    }

    /// Fills `path` with `fill`, its gradient spanning `bounds`.
    pub fn fill_over(&mut self, path: &Path, fill: &Fill, bounds: Rect, clip: Rect) {
        let clip = clip.intersect(self.rect);
        match fill.gradient(bounds, (self.rect.x, self.rect.y)) {
            None => {
                let color = fill.color();
                if color.a > 0.0 {
                    self.frame.fill_path(path, FillRule::NonZero, color, clip);
                }
            }
            Some(g) => {
                let rule = FillRule::NonZero;
                (self.frame).fill_path_gradient(path, rule, g.shape, &g.stops, g.area, clip);
            }
        }
    }

    /// Strokes the outline of `path`.
    pub fn stroke_path(&mut self, path: &Path, st: &LineStyle, clip: Rect) {
        if st.width <= 0.0 || st.ink().a <= 0.0 {
            return;
        }
        let clip = clip.intersect(self.rect);
        self.frame.stroke_path(path, st.stroke(), st.ink(), clip);
    }

    /// Strokes the outline of `path` in `fill`, its gradient spanning `bounds`.
    pub fn stroke_path_with(
        &mut self,
        path: &Path,
        st: &LineStyle,
        fill: &Fill,
        bounds: Rect,
        clip: Rect,
    ) {
        match fill.clone().faded(st.opacity).gradient(bounds, (self.rect.x, self.rect.y)) {
            None => self.stroke_path(path, st, clip),
            Some(g) => {
                if st.width <= 0.0 {
                    return;
                }
                let clip = clip.intersect(self.rect);
                let style = st.stroke();
                (self.frame).stroke_path_gradient(path, style, g.shape, &g.stops, g.area, clip);
            }
        }
    }

    /// Strokes a polyline.
    pub fn polyline(&mut self, pts: &[(f32, f32)], st: &LineStyle, clip: Rect) {
        if pts.len() < 2 || st.width <= 0.0 {
            return;
        }
        let mut path = std::mem::take(&mut self.path);
        path.clear();
        path.move_to(pts[0].0, pts[0].1);
        for &(x, y) in &pts[1..] {
            path.line_to(x, y);
        }
        self.stroke_path(&path, st, clip);
        self.path = path;
    }

    /// A straight line, with flat ends unless the style says otherwise.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), st: &LineStyle, clip: Rect) {
        if st.width <= 0.0 {
            return;
        }
        if st.dash.is_none() && st.cap == LineCap::Butt {
            // A level or upright line is a rectangle.
            let hw = st.width / 2.0;
            let clip = clip.intersect(self.rect);
            if a.1 == b.1 {
                let r = Rect::new(a.0.min(b.0), a.1 - hw, (b.0 - a.0).abs(), st.width);
                return self.fill_rect(r.intersect(clip), &Fill::Solid(st.ink()));
            }
            if a.0 == b.0 {
                let r = Rect::new(a.0 - hw, a.1.min(b.1), st.width, (b.1 - a.1).abs());
                return self.fill_rect(r.intersect(clip), &Fill::Solid(st.ink()));
            }
        }
        self.polyline(&[a, b], st, clip);
    }

    /// Strokes a rectangle's outline centered on its edges, as canvas does.
    pub fn stroke_rect(&mut self, r: Rect, st: &LineStyle) {
        let r = normalize(r);
        let mut path = std::mem::take(&mut self.path);
        path.clear();
        path.rect(r);
        let clip = self.rect;
        self.stroke_path(&path, st, clip);
        self.path = path;
    }
}

/// Adds a rounded rectangle to `path` as zrender builds one: radii (top left, top right, bottom
/// right, bottom left) too large for a side shrink in proportion.
pub fn round_rect(path: &mut Path, r: Rect, radii: [f32; 4]) {
    let r = normalize(r);
    let [mut r1, mut r2, mut r3, mut r4] = radii.map(|x| x.max(0.0));
    let fit = |a: &mut f32, b: &mut f32, side: f32| {
        let total = *a + *b;
        if total > side && total > 0.0 {
            *a *= side / total;
            *b *= side / total;
        }
    };
    fit(&mut r1, &mut r2, r.w);
    fit(&mut r3, &mut r4, r.w);
    fit(&mut r2, &mut r3, r.h);
    fit(&mut r1, &mut r4, r.h);
    path.close();
    path.move_to(r.x + r1, r.y);
    path.line_to(r.right() - r2, r.y);
    if r2 > 0.0 {
        path.arc((r.right() - r2, r.y + r2), r2, -FRAC_PI_2, 0.0);
    }
    path.line_to(r.right(), r.bottom() - r3);
    if r3 > 0.0 {
        path.arc((r.right() - r3, r.bottom() - r3), r3, 0.0, FRAC_PI_2);
    }
    path.line_to(r.x + r4, r.bottom());
    if r4 > 0.0 {
        path.arc((r.x + r4, r.bottom() - r4), r4, FRAC_PI_2, PI);
    }
    path.line_to(r.x, r.y + r1);
    if r1 > 0.0 {
        path.arc((r.x + r1, r.y + r1), r1, PI, PI + FRAC_PI_2);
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

/// The smallest upright rectangle around a `w` × `h` box aligned on `at` and turned
/// `rotation` radians about it, counterclockwise as `ECharts` turns.
pub fn turned_box(
    (x, y): (f32, f32),
    w: f32,
    h: f32,
    align: Align,
    valign: VAlign,
    rotation: f32,
) -> Rect {
    let left = match align {
        Align::Left => 0.0,
        Align::Center => -w / 2.0,
        Align::Right => -w,
    };
    let top = match valign {
        VAlign::Top => 0.0,
        VAlign::Middle => -h / 2.0,
        VAlign::Bottom => -h,
    };
    if rotation == 0.0 {
        return Rect::new(x + left, y + top, w, h);
    }
    let corners = turned_corners((x, y), w, h, align, valign, rotation);
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (px, py) in corners {
        (x0, y0, x1, y1) = (x0.min(px), y0.min(py), x1.max(px), y1.max(py));
    }
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// The corners of a `w` × `h` box aligned on `at` and turned `rotation` radians about it,
/// counterclockwise as `ECharts` turns: top left, top right, bottom right and bottom left
/// before the turn.
pub fn turned_corners(
    (x, y): (f32, f32),
    w: f32,
    h: f32,
    align: Align,
    valign: VAlign,
    rotation: f32,
) -> [(f32, f32); 4] {
    let left = match align {
        Align::Left => 0.0,
        Align::Center => -w / 2.0,
        Align::Right => -w,
    };
    let top = match valign {
        VAlign::Top => 0.0,
        VAlign::Middle => -h / 2.0,
        VAlign::Bottom => -h,
    };
    let (sin, cos) = rotation.sin_cos();
    [
        (left, top),
        (left + w, top),
        (left + w, top + h),
        (left, top + h),
    ]
    .map(|(lx, ly)| (x + cos * lx + sin * ly, y - sin * lx + cos * ly))
}

/// zrender's `BoundingRect.intersect`: whether `a` and `b` overlap once each is shrunk by
/// `touch` on every side.
pub fn rects_intersect(a: Rect, b: Rect, touch: f32) -> bool {
    let (ax0, ax1, ay0, ay1) = (
        a.x + touch,
        a.right() - touch,
        a.y + touch,
        a.bottom() - touch,
    );
    let (bx0, bx1, by0, by1) = (
        b.x + touch,
        b.right() - touch,
        b.y + touch,
        b.bottom() - touch,
    );
    if ax0 > ax1 || ay0 > ay1 || bx0 > bx1 || by0 > by1 {
        return false;
    }
    !(ax1 < bx0 || bx1 < ax0 || ay1 < by0 || by1 < ay0)
}

/// zrender's `OrientedBoundingRect.intersect`: whether two turned boxes, given by their corners
/// as [`turned_corners`] gives them, overlap on each of their four axes once each extent is
/// shrunk by `touch` at both ends.
pub fn corners_intersect(a: &[(f32, f32); 4], b: &[(f32, f32); 4], touch: f32) -> bool {
    let axes = |c: &[(f32, f32); 4]| {
        [c[1], c[3]].map(|(x, y)| {
            let (dx, dy) = (x - c[0].0, y - c[0].1);
            let len = (dx * dx + dy * dy).sqrt();
            if len > 0.0 {
                (dx / len, dy / len)
            } else {
                (0.0, 0.0)
            }
        })
    };
    let extent = |axis: (f32, f32), c: &[(f32, f32); 4]| {
        let (mut min, mut max) = (f32::MAX, f32::MIN);
        for &(x, y) in c {
            let p = x * axis.0 + y * axis.1;
            (min, max) = (min.min(p), max.max(p));
        }
        (min + touch, max - touch)
    };
    for axis in axes(a).into_iter().chain(axes(b)) {
        let ((a0, a1), (b0, b1)) = (extent(axis, a), extent(axis, b));
        if a1 < a0 || b1 < b0 || a1 < b0 || a0 > b1 {
            return false;
        }
    }
    true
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

/// Where zrender's `calculateTextPosition` puts a label at `position` of `rect`, `distance`
/// away: the anchor and its alignment. Other positions are `right`.
pub fn text_anchor(rect: Rect, position: &str, distance: f32) -> ((f32, f32), Align, VAlign) {
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    match position {
        "left" => ((x - distance, cy), Align::Right, VAlign::Middle),
        "top" => ((cx, y - distance), Align::Center, VAlign::Bottom),
        "bottom" => ((cx, y + h + distance), Align::Center, VAlign::Top),
        "inside" => ((cx, cy), Align::Center, VAlign::Middle),
        "insideLeft" => ((x + distance, cy), Align::Left, VAlign::Middle),
        "insideRight" => ((x + w - distance, cy), Align::Right, VAlign::Middle),
        "insideTop" => ((cx, y + distance), Align::Center, VAlign::Top),
        "insideBottom" => ((cx, y + h - distance), Align::Center, VAlign::Bottom),
        "insideTopLeft" => ((x + distance, y + distance), Align::Left, VAlign::Top),
        "insideTopRight" => ((x + w - distance, y + distance), Align::Right, VAlign::Top),
        "insideBottomLeft" => (
            (x + distance, y + h - distance),
            Align::Left,
            VAlign::Bottom,
        ),
        "insideBottomRight" => (
            (x + w - distance, y + h - distance),
            Align::Right,
            VAlign::Bottom,
        ),
        _ => ((x + w + distance, cy), Align::Left, VAlign::Middle),
    }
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

/// Reads `borderRadius` as zrender does: a number, or one to four numbers clockwise from the top
/// left corner.
pub fn radii(v: &Value) -> [f32; 4] {
    match v {
        Value::Number(n) => [*n as f32; 4],
        Value::Array(items) => {
            let g = |i: usize| items.get(i).and_then(|v| v.num()).unwrap_or(0.0) as f32;
            match items.len() {
                0 => [0.0; 4],
                1 => [g(0); 4],
                2 => [g(0), g(1), g(0), g(1)],
                3 => [g(0), g(1), g(2), g(1)],
                _ => [g(0), g(1), g(2), g(3)],
            }
        }
        _ => [0.0; 4],
    }
}

/// Coverage summed over a pixel grid, for marks too many to fill one by one (`ECharts`' large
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
            for (c, sum) in run.iter_mut().enumerate() {
                let i = r * self.w + c;
                *sum += self.diff[i];
                let a = (*sum + self.direct[i]).clamp(0.0, 1.0) * color.a;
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
