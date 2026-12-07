//! Paths of lines and curves, filled with [`Frame::fill_path`](crate::Frame::fill_path) or
//! outlined with [`Frame::stroke_path`](crate::Frame::stroke_path), and the paints that fill them.

use std::f32::consts::{FRAC_PI_2, TAU};

use crate::{Color, Rect};

/// How overlapping parts of a path count as inside, as in SVG and the HTML canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FillRule {
    /// Inside where the outlines wind around a point a nonzero number of times.
    #[default]
    NonZero,
    /// Inside where a ray from a point crosses the outlines an odd number of times: overlaps and
    /// inner contours make holes.
    EvenOdd,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Verb {
    Move,
    Line,
    Quad,
    Cubic,
    Close,
}

/// A shape of contours made of lines, quadratic and cubic curves and arcs, in logical pixels.
///
/// Filled, every contour is closed; outlined, only those ended with [`Path::close`] are.
///
/// # Examples
///
/// ```
/// # use cpui_render::{Color, FillRule, Paint, Path};
/// # cpui_render::doctest::frame(|frame| {
/// // A ring: the inner circle runs the other way, so it is a hole.
/// let mut ring = Path::new();
/// ring.circle(60.0, 60.0, 40.0).circle_reversed(60.0, 60.0, 24.0);
/// let clip = frame.bounds();
/// frame.fill_path(&ring, &Paint::solid(Color::hex(0x2563eb)), FillRule::NonZero, clip);
/// # });
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path {
    verbs: Vec<Verb>,
    points: Vec<(f32, f32)>,
    /// The first point of the open contour, for `close` and implicit moves.
    start: Option<(f32, f32)>,
}

impl Path {
    /// An empty path.
    pub fn new() -> Path {
        Path::default()
    }

    /// Removes every contour, keeping the memory.
    pub fn clear(&mut self) {
        self.verbs.clear();
        self.points.clear();
        self.start = None;
    }

    /// Whether the path has no contours.
    pub fn is_empty(&self) -> bool {
        self.verbs.is_empty()
    }

    fn last(&self) -> Option<(f32, f32)> {
        if self.verbs.last() == Some(&Verb::Close) {
            return self.start;
        }
        self.points.last().copied()
    }

    /// Starts a contour at `(x, y)`.
    pub fn move_to(&mut self, x: f32, y: f32) -> &mut Path {
        self.verbs.push(Verb::Move);
        self.points.push((x, y));
        self.start = Some((x, y));
        self
    }

    /// Continues the contour from the last point; the first call of a contour starts it there,
    /// so that moves can be left out.
    fn ensure_start(&mut self, at: (f32, f32)) {
        if self.start.is_none() || self.verbs.last() == Some(&Verb::Close) {
            let from = self.last().unwrap_or(at);
            self.move_to(from.0, from.1);
        }
    }

    /// A line to `(x, y)`.
    pub fn line_to(&mut self, x: f32, y: f32) -> &mut Path {
        self.ensure_start((x, y));
        self.verbs.push(Verb::Line);
        self.points.push((x, y));
        self
    }

    /// A quadratic curve to `(x, y)` pulled toward `(cx, cy)`.
    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) -> &mut Path {
        self.ensure_start((cx, cy));
        self.verbs.push(Verb::Quad);
        self.points.extend([(cx, cy), (x, y)]);
        self
    }

    /// A cubic curve to `(x, y)` with the control points `(c1x, c1y)` and `(c2x, c2y)`.
    pub fn cubic_to(&mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) -> &mut Path {
        self.ensure_start((c1x, c1y));
        self.verbs.push(Verb::Cubic);
        self.points.extend([(c1x, c1y), (c2x, c2y), (x, y)]);
        self
    }

    /// Closes the contour with a line back to its start.
    pub fn close(&mut self) -> &mut Path {
        if self.start.is_some() && !matches!(self.verbs.last(), None | Some(Verb::Close)) {
            self.verbs.push(Verb::Close);
        }
        self
    }

    /// An arc of the circle around `(cx, cy)` with radius `r`, from angle `from` to `to`
    /// (radians, 0 pointing right, growing clockwise on screen), joined to the contour with a
    /// line, as in the HTML canvas. Counterclockwise when `to < from`. A turn or more draws the
    /// whole circle.
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, from: f32, to: f32) -> &mut Path {
        let sweep = (to - from).clamp(-TAU, TAU);
        let first = (cx + r * from.cos(), cy + r * from.sin());
        if self.start.is_none() || self.verbs.last() == Some(&Verb::Close) {
            self.move_to(first.0, first.1);
        } else {
            self.line_to(first.0, first.1);
        }
        if r <= 0.0 || sweep == 0.0 {
            return self;
        }
        // Cubic pieces of at most a quarter turn: within 0.03% of the radius.
        let pieces = (sweep.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
        let step = sweep / pieces as f32;
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        let mut a = from;
        for _ in 0..pieces {
            let b = a + step;
            let (sa, ca, sb, cb) = (a.sin(), a.cos(), b.sin(), b.cos());
            self.cubic_to(
                cx + r * (ca - k * sa),
                cy + r * (sa + k * ca),
                cx + r * (cb + k * sb),
                cy + r * (sb - k * cb),
                cx + r * cb,
                cy + r * sb,
            );
            a = b;
        }
        self
    }

    /// A closed rectangle, clockwise.
    pub fn rect(&mut self, rect: Rect) -> &mut Path {
        self.move_to(rect.x, rect.y)
            .line_to(rect.right(), rect.y)
            .line_to(rect.right(), rect.bottom())
            .line_to(rect.x, rect.bottom())
            .close()
    }

    /// A closed circle, clockwise.
    pub fn circle(&mut self, cx: f32, cy: f32, r: f32) -> &mut Path {
        self.move_to(cx + r, cy);
        self.arc(cx, cy, r, 0.0, TAU).close()
    }

    /// A closed circle, counterclockwise: a hole in a clockwise shape under
    /// [`FillRule::NonZero`].
    pub fn circle_reversed(&mut self, cx: f32, cy: f32, r: f32) -> &mut Path {
        self.move_to(cx + r, cy);
        self.arc(cx, cy, r, 0.0, -TAU).close()
    }

    /// The bounds of the points, control points included; `None` when empty.
    pub fn bounds(&self) -> Option<Rect> {
        let mut it = self.points.iter();
        let &(x, y) = it.next()?;
        let (mut x0, mut y0, mut x1, mut y1) = (x, y, x, y);
        for &(x, y) in it {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
    }

    /// Calls `contour` with the points of each contour, curves flattened to lines no farther than
    /// `tolerance` from them, every point multiplied by `scale`, and whether it was closed.
    pub fn flatten(&self, scale: f32, tolerance: f32, mut contour: impl FnMut(&[(f32, f32)], bool)) {
        let mut out = Vec::new();
        self.flatten_into(scale, tolerance, &mut out, &mut contour);
    }

    pub(crate) fn flatten_into(
        &self,
        scale: f32,
        tolerance: f32,
        out: &mut Vec<(f32, f32)>,
        contour: &mut impl FnMut(&[(f32, f32)], bool),
    ) {
        let tolerance = tolerance.max(1e-3);
        let p = |(x, y): (f32, f32)| (x * scale, y * scale);
        out.clear();
        let mut i = 0;
        for &verb in &self.verbs {
            match verb {
                Verb::Move => {
                    if out.len() > 1 {
                        contour(out, false);
                    }
                    out.clear();
                    out.push(p(self.points[i]));
                    i += 1;
                }
                Verb::Line => {
                    out.push(p(self.points[i]));
                    i += 1;
                }
                Verb::Quad => {
                    let from = *out.last().unwrap_or(&p(self.points[i]));
                    let (c, to) = (p(self.points[i]), p(self.points[i + 1]));
                    let dd = len(from.0 - 2.0 * c.0 + to.0, from.1 - 2.0 * c.1 + to.1);
                    let n = pieces((0.25 * dd / tolerance).sqrt());
                    for k in 1..=n {
                        let t = k as f32 / n as f32;
                        let u = 1.0 - t;
                        out.push((
                            u * u * from.0 + 2.0 * u * t * c.0 + t * t * to.0,
                            u * u * from.1 + 2.0 * u * t * c.1 + t * t * to.1,
                        ));
                    }
                    i += 2;
                }
                Verb::Cubic => {
                    let from = *out.last().unwrap_or(&p(self.points[i]));
                    let (c1, c2, to) = (p(self.points[i]), p(self.points[i + 1]), p(self.points[i + 2]));
                    let dd = len(from.0 - 2.0 * c1.0 + c2.0, from.1 - 2.0 * c1.1 + c2.1)
                        .max(len(c1.0 - 2.0 * c2.0 + to.0, c1.1 - 2.0 * c2.1 + to.1));
                    let n = pieces((0.75 * dd / tolerance).sqrt());
                    for k in 1..=n {
                        let t = k as f32 / n as f32;
                        let u = 1.0 - t;
                        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                        out.push((
                            a * from.0 + b * c1.0 + c * c2.0 + d * to.0,
                            a * from.1 + b * c1.1 + c * c2.1 + d * to.1,
                        ));
                    }
                    i += 3;
                }
                Verb::Close => {
                    if out.len() > 1 {
                        contour(out, true);
                    }
                    // A contour continuing after a close starts again where it closed.
                    let start = *out.first().unwrap_or(&(0.0, 0.0));
                    out.clear();
                    out.push(start);
                }
            }
        }
        if out.len() > 1 && self.verbs.last() != Some(&Verb::Close) {
            contour(out, false);
        }
    }
}

fn len(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

fn pieces(n: f32) -> usize {
    if n.is_finite() { (n.ceil() as usize).clamp(1, 1000) } else { 1 }
}

/// What a path is filled with.
///
/// Gradient positions are in logical pixels, like the path. Colors between stops are mixed in
/// sRGB, as browsers mix them.
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    /// One color.
    Solid(Color),
    /// Colors along a line, constant across it.
    Linear {
        /// Where offset 0 is.
        from: (f32, f32),
        /// Where offset 1 is.
        to: (f32, f32),
        /// Offsets 0–1 in increasing order, with their colors.
        stops: Vec<(f32, Color)>,
    },
    /// Colors by distance from a point.
    Radial {
        /// Where offset 0 is.
        center: (f32, f32),
        /// The distance of offset 1.
        radius: f32,
        /// Offsets 0–1 in increasing order, with their colors.
        stops: Vec<(f32, Color)>,
    },
}

impl Paint {
    /// A single color.
    pub fn solid(color: Color) -> Paint {
        Paint::Solid(color)
    }

    /// A linear gradient; see [`Paint::Linear`].
    pub fn linear(from: (f32, f32), to: (f32, f32), stops: &[(f32, Color)]) -> Paint {
        Paint::Linear { from, to, stops: stops.to_vec() }
    }

    /// A radial gradient; see [`Paint::Radial`].
    pub fn radial(center: (f32, f32), radius: f32, stops: &[(f32, Color)]) -> Paint {
        Paint::Radial { center, radius, stops: stops.to_vec() }
    }
}

/// The color at offset `t` of `stops`, held at the first and last stop beyond them.
pub(crate) fn stop_color(stops: &[(f32, Color)], t: f32) -> Color {
    let Some(&(first_t, first)) = stops.first() else {
        return Color::hex(0).alpha(0.0);
    };
    if t <= first_t {
        return first;
    }
    for w in stops.windows(2) {
        let ((t0, c0), (t1, c1)) = (w[0], w[1]);
        if t <= t1 {
            let k = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 };
            return c0.mix(c1, k);
        }
    }
    stops[stops.len() - 1].1
}
